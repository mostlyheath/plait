mod args;
mod output;
#[cfg(test)]
mod tests;
mod versions;
mod wire;
mod write;

use args::{Command, Message};
use output::{Failure, Output, invalid_request};
use plait_client::host::{Client, ThreadSnapshots, check_request_size, watch_request};
use plait_protocol::host::{
    ApprovalMode, ModelChoice, PROTOCOL_VERSION, QueueMode, REQUEST_LIMIT, Request, ThreadSummary,
    ThreadsPage,
    automations::{self, DetailReply, ListReply},
    harness::HarnessId,
};
use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use wire::{HostFrame, Wire};

fn threads_request(checkout: Option<PathBuf>, version: u32, minimum: u32) -> Request {
    if version < 3
        && minimum <= 1
        && let Some(checkout) = checkout
    {
        return Request::ListThreads {
            checkout,
            identity: None,
        };
    }
    Request::ListThreadsPage {
        checkout,
        protocol_version: version.min(3).max(minimum),
        limit: None,
        cursor: None,
        archived: false,
        pinned_only: false,
    }
}

fn read_stdin(reader: impl Read) -> Result<String, Failure> {
    let mut bytes = Vec::new();
    reader
        .take(REQUEST_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > REQUEST_LIMIT {
        return Err(Failure::usage(
            "Message exceeds the host's 64 KiB request limit.",
        ));
    }
    String::from_utf8(bytes).map_err(|_| Failure::usage("Standard input must be valid UTF-8."))
}

fn preflight_id(supplied: Option<&str>, generated: &mut Option<String>) -> String {
    if let Some(id) = supplied {
        return id.to_owned();
    }
    let id = write::generate_id();
    *generated = Some(id.clone());
    id
}

fn preflight(command: &mut Command, stdin: impl Read) -> Result<Option<String>, Failure> {
    // Check the mandatory fields with the real request ID before the host_info
    // probe. The transport checks the final frame again after negotiation adds
    // any version-specific fields.
    let mut generated = None;
    match command {
        Command::Automation(id) => {
            check_request_size(&automations::Request::GetAutomation { id: id.clone() })?
        }
        Command::AutomationRun { id, click_id } => {
            let probe_id = preflight_id(click_id.as_deref(), &mut generated);
            check_request_size(&automations::Request::RunAutomationNow {
                id: id.clone(),
                request_id: probe_id,
            })?;
        }
        Command::Show(id) | Command::Watch(id) => {
            check_request_size(&watch_request(id.clone(), 1))?
        }
        Command::Stop(id) => check_request_size(&Request::Stop {
            thread_id: id.clone(),
        })?,
        Command::Threads {
            checkout,
            all: false,
        } => {
            let path = match checkout.take() {
                Some(path) => std::path::absolute(path)?,
                None => env::current_dir()?,
            };
            *checkout = Some(path);
            check_request_size(&threads_request(checkout.clone(), 1, 1))?;
        }
        Command::New {
            checkout,
            harness,
            model,
            mode,
            thinking,
            request_id,
        } => {
            let path = match checkout.take() {
                Some(path) => std::path::absolute(path)?,
                None => env::current_dir()?,
            };
            *checkout = Some(path.clone());
            let probe_model = model.clone().unwrap_or_else(|| ModelChoice {
                provider: String::new(),
                model_id: String::new(),
            });
            let probe_id = preflight_id(request_id.as_deref(), &mut generated);
            let probe = Request::create_thread(
                path,
                &probe_model,
                probe_id,
                *thinking,
                harness.unwrap_or(HarnessId::Pi),
                PROTOCOL_VERSION,
            )
            .with_mode(mode.clone());
            check_request_size(&probe)?;
        }
        Command::Send {
            thread,
            message,
            queue,
            request_id,
        } => {
            if matches!(message, Message::Stdin) {
                *message = Message::StdinText(read_stdin(stdin)?);
            }
            let text = match message {
                Message::Text(text) | Message::StdinText(text) => text,
                Message::Stdin => unreachable!("stdin loaded above"),
            };
            if text.trim().is_empty() {
                return Err(Failure::usage("Message text must not be empty."));
            }
            let probe_id = preflight_id(request_id.as_deref(), &mut generated);
            let probe = if *queue {
                Request::submit_when_busy(
                    thread.clone(),
                    probe_id,
                    text.clone(),
                    ApprovalMode::Ask,
                    QueueMode::FollowUp,
                )
            } else {
                Request::submit(thread.clone(), probe_id, text.clone(), None)
            };
            check_request_size(&probe)?;
        }
        _ => {}
    }
    Ok(generated)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ThreadListing {
    threads: Vec<ThreadSummary>,
    // Only legacy replies may omit the field. An explicit null ends a page sequence.
    #[serde(default, deserialize_with = "present_cursor")]
    next_cursor: Option<Option<String>>,
}

fn present_cursor<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

fn read_thread_page(
    client: &impl Wire,
    request: &Request,
    host: &versions::Negotiated,
) -> Result<(ThreadsPage, Vec<u8>), Failure> {
    let frame = client
        .read_reply::<ThreadListing>(&request.with_thread_fields(host.pins(), host.agents()))?;
    let (listing, line) = output::unpack(frame)?;
    let next_cursor = match listing.next_cursor {
        Some(cursor) => cursor,
        None if host.version < 3 => None,
        None => return Err(Failure::new(1, "Host thread page is missing next_cursor.")),
    };
    Ok((
        ThreadsPage {
            threads: listing.threads,
            next_cursor,
        },
        line,
    ))
}

fn pin_thread_checkout(request: &mut Request, threads: &[ThreadSummary]) -> Result<(), Failure> {
    let Some(first) = threads.first() else {
        return Ok(());
    };
    let root = match request {
        Request::ListThreadsPage {
            checkout: Some(root),
            cursor,
            ..
        } => {
            // The initial path can be a symlink or a subdirectory of the checkout.
            if cursor.is_none() {
                root.clone_from(&first.checkout);
            }
            &*root
        }
        Request::ListThreads { .. } => &first.checkout,
        _ => return Ok(()),
    };
    if threads.iter().any(|thread| thread.checkout != *root) {
        return Err(Failure::new(
            1,
            "Host returned a thread from a different checkout.",
        ));
    }
    Ok(())
}

fn advance_thread_page(
    request: &mut Request,
    page: &ThreadsPage,
    cursors: &mut HashSet<String>,
    count: &mut usize,
) -> Result<(), Failure> {
    const PAGE_SIZE: usize = 100; // The host's default when limit is omitted.
    const MAX_THREADS: usize = 10_000;
    let entries = page.threads.len();
    *count += entries;
    if matches!(request, Request::ListThreadsPage { .. }) && entries > PAGE_SIZE {
        return Err(Failure::new(
            1,
            "Host returned more than 100 threads in one page.",
        ));
    }
    if *count > MAX_THREADS || (*count == MAX_THREADS && page.next_cursor.is_some()) {
        return Err(Failure::new(1, "Thread listing exceeds 10,000 entries."));
    }
    if let Some(next) = &page.next_cursor {
        let Request::ListThreadsPage { cursor, .. } = request else {
            return Err(Failure::new(
                1,
                "Unexpected cursor in a legacy thread listing.",
            ));
        };
        if entries == 0 || next.is_empty() || !cursors.insert(next.clone()) {
            return Err(Failure::new(1, "Host thread pagination did not advance."));
        }
        *cursor = Some(next.clone());
    }
    Ok(())
}

fn list_threads(
    client: &impl Wire,
    checkout: Option<PathBuf>,
    host: &versions::Negotiated,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let minimum = host.info.as_ref().map_or(1, |info| info.protocol_min);
    let mut request = threads_request(checkout, host.version, minimum);
    let mut threads = Vec::new();
    let mut cursors = HashSet::new();
    let mut count = 0;

    loop {
        let (page, line) = read_thread_page(client, &request, host)?;
        pin_thread_checkout(&mut request, &page.threads)?;
        advance_thread_page(&mut request, &page, &mut cursors, &mut count)?;
        plait_client::navigation::merge_threads(&mut threads, page.threads)
            .map_err(|message| Failure::new(1, message))?;
        if out.json {
            out.writer.write_all(&line)?;
        }
        if page.next_cursor.is_none() {
            break;
        }
    }
    if !out.json {
        output::threads(&mut out.writer, &threads)?;
    }
    Ok(())
}

pub(crate) fn unsupported_automations(line: Vec<u8>) -> Failure {
    Failure {
        line: Some(line),
        ..Failure::new(5, "This host does not support automations.")
    }
}

fn show(
    client: &impl Wire,
    thread: String,
    host: &versions::Negotiated,
    follow: bool,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let request = watch_request(thread.clone(), host.version);
    let request = request.with_thread_fields(host.pins(), host.agents());
    let mut lines = client.lines(&request)?;
    let mut snapshots = ThreadSnapshots::new(thread);
    loop {
        let line = lines()?;
        out.reply(
            HostFrame {
                result: snapshots.decode(&line),
                line,
            },
            output::snapshot,
        )?;
        if !follow {
            return Ok(());
        }
    }
}

fn execute(
    client: &impl Wire,
    command: Command,
    socket: &Path,
    generated_id: Option<&str>,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let ctx = write::Context {
        socket,
        json: out.json,
        generated_id,
    };
    // Build recovery before negotiating so any pre-request error on a repeated
    // write keeps exit 7 and prints the repeat line.
    let repeat_recovery = write::repeated_recovery(&command, &ctx);
    let mut host = match versions::connect(client, &command) {
        Ok(host) => host,
        Err(error) => {
            return Err(match repeat_recovery {
                Some(recovery) => recovery.still_unknown(&error.message, error.line),
                None => error,
            });
        }
    };
    match command {
        Command::Status => {
            let mut frame = match host.status {
                Some(frame) => frame,
                None => client.read_reply(&versions::status(host.version))?,
            };
            if matches!(&frame.result, Ok(status) if status.protocol_version != host.version) {
                return Err(Failure::new(
                    1,
                    "Host returned an unexpected status protocol version.",
                ));
            }
            if out.json
                && frame.result.is_ok()
                && let Some(info) = &host.info
            {
                frame.line = plait_client::host::status_line_with_info(&frame.line, info)?;
            }
            out.reply(frame, |w, s| output::status(w, s, host.info.as_ref()))
        }
        Command::Threads { checkout, .. } => list_threads(client, checkout, &host, out),
        Command::Watch(thread) => show(client, thread, &host, true, out),
        Command::Show(thread) => show(client, thread, &host, false, out),
        Command::New {
            checkout,
            harness,
            model,
            mode,
            thinking,
            request_id,
        } => write::create_thread(
            client,
            write::NewThread {
                checkout,
                harness,
                model,
                mode,
                thinking,
                request_id,
            },
            &mut host,
            &ctx,
            out,
        ),
        Command::Send {
            thread,
            message,
            queue,
            request_id,
        } => write::send(
            client,
            write::SendMessage {
                thread,
                message,
                queue,
                request_id,
            },
            &host,
            &ctx,
            out,
        ),
        Command::Stop(thread) => write::stop(client, thread, &host, &ctx, out),
        Command::Automations => {
            let frame = client.read_reply(&automations::Request::ListAutomations)?;
            if invalid_request(&frame) {
                return Err(unsupported_automations(frame.line));
            }
            out.reply(frame, |w, list: &ListReply| {
                output::automations(w, &list.automations)
            })
        }
        Command::Automation(id) => {
            let frame =
                client.read_reply(&automations::Request::GetAutomation { id: id.clone() })?;
            // A rejected detail needs the versionless list probe to distinguish old hosts from bad IDs.
            if invalid_request(&frame) {
                let probe = client
                    .read_reply::<serde::de::IgnoredAny>(&automations::Request::ListAutomations)?;
                if invalid_request(&probe) {
                    return Err(unsupported_automations(frame.line));
                }
                output::unpack(probe)?;
            }
            if matches!(&frame.result, Ok(DetailReply { automation, .. }) if automation.id != id) {
                return Err(Failure::new(1, "Host returned a different automation."));
            }
            out.reply(frame, |w, detail| output::automation(w, &detail.automation))
        }
        Command::AutomationRun { id, click_id } => {
            write::run_automation(client, id, click_id, &ctx, out)
        }
        Command::Help(_) => unreachable!("help is handled before connecting"),
    }
}

/// The request or click ID a repeated write names, if this is one.
fn repeat_id(command: &Command) -> Option<&str> {
    match command {
        Command::New { request_id, .. } | Command::Send { request_id, .. } => request_id.as_deref(),
        Command::AutomationRun { click_id, .. } => click_id.as_deref(),
        _ => None,
    }
}

/// Without a socket there is no repeat line to print, but a repeat still
/// leaves the first attempt's outcome unknown, so keep exit 7 and the ID.
fn unknown_without_socket(reason: &str, id: &str) -> Failure {
    Failure {
        code: 7,
        message: format!(
            "Outcome of the first attempt is still unknown: {reason}\nID: {id}\nRestore the socket path the first attempt used, then repeat the command with the same ID."
        ),
        line: None,
    }
}

fn resolve_socket(
    flag: Option<PathBuf>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, Failure> {
    plait_client::local_socket::resolve(flag, env).map_err(|error| match error {
        plait_client::host::Error::Protocol(message) => Failure::usage(message),
        other => other.into(),
    })
}

fn report_failure(
    error: Failure,
    json: bool,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> u8 {
    if error.code == 7 {
        // Print recovery guidance first so a broken stdout pipe cannot lose
        // the recovery ID or erase exit 7.
        let _ = writeln!(stderr, "plait: {}", error.message);
        let _ = stderr.flush();
        if json
            && let Some(line) = &error.line
            && let Err(io_err) = stdout.write_all(line).and_then(|()| stdout.flush())
        {
            let _ = writeln!(stderr, "plait: {io_err}");
        }
        return 7;
    }
    if json
        && let Some(line) = &error.line
        && let Err(io_err) = stdout.write_all(line).and_then(|()| stdout.flush())
    {
        let _ = writeln!(stderr, "plait: {io_err}");
        return 1;
    }
    let _ = writeln!(stderr, "plait: {}", error.message);
    error.code
}

fn run(stdout: &mut impl Write, stderr: &mut impl Write) -> u8 {
    let mut args = match args::parse(
        env::args_os().skip(1),
        env::var_os("PLAIT_THREAD_ID"),
        env::var_os("PLAIT_RUN").is_some(),
    ) {
        Ok(args) => args,
        Err(error) => return report_failure(error, false, stdout, stderr),
    };
    let json = args.json;
    let mut out = Output {
        writer: stdout,
        json,
    };
    if let Command::Help(usage) = args.command {
        return match out.writer.write_all(usage.as_bytes()) {
            Ok(()) => 0,
            Err(error) => report_failure(error.into(), false, out.writer, stderr),
        };
    }
    let socket = match resolve_socket(args.socket, |name| env::var_os(name)) {
        Ok(path) => path,
        Err(error) => {
            let error = match repeat_id(&args.command) {
                Some(id) => unknown_without_socket(&error.message, id),
                None => error,
            };
            return report_failure(error, json, out.writer, stderr);
        }
    };
    let generated_id = match preflight(&mut args.command, io::stdin().lock()) {
        Ok(id) => id,
        Err(error) => {
            // A repeat that fails its own checks still leaves the first
            // attempt's outcome unknown, so it keeps exit 7 and the repeat line.
            let ctx = write::Context {
                socket: &socket,
                json,
                generated_id: None,
            };
            let error = match write::repeated_recovery(&args.command, &ctx) {
                Some(recovery) => recovery.still_unknown(&error.message, None),
                None => error,
            };
            return report_failure(error, json, out.writer, stderr);
        }
    };
    let client = match Client::local(Some(socket.clone())).map_err(|error| match error {
        plait_client::host::Error::Protocol(message) => Failure::usage(message),
        other => other.into(),
    }) {
        Ok(client) => client,
        Err(error) => return report_failure(error, json, out.writer, stderr),
    };
    match execute(
        &client,
        args.command,
        &socket,
        generated_id.as_deref(),
        &mut out,
    ) {
        Ok(()) => 0,
        Err(error) => report_failure(error, json, out.writer, stderr),
    }
}

fn main() -> ExitCode {
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    ExitCode::from(run(&mut stdout, &mut stderr))
}
