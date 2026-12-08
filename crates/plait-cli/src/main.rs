mod args;
mod output;
#[cfg(test)]
mod tests;
mod versions;
mod wire;

use args::Command;
use output::{Failure, Output, invalid_request};
use plait_client::host::{Client, ThreadSnapshots, check_request_size, watch_request};
use plait_protocol::host::{
    Request, ThreadSummary, ThreadsPage,
    automations::{self, DetailReply, ListReply},
};
use std::{
    collections::HashSet,
    env,
    io::{self, Write},
    path::PathBuf,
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

fn preflight(command: &mut Command) -> Result<(), Failure> {
    // Check the mandatory fields before the host_info probe. The transport checks
    // the final frame again after negotiation adds any version-specific fields.
    match command {
        Command::Automation(id) => {
            check_request_size(&automations::Request::GetAutomation { id: id.clone() })?
        }
        Command::Show(id) | Command::Watch(id) => {
            check_request_size(&watch_request(id.clone(), 1))?
        }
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
        _ => {}
    }
    Ok(())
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

fn unsupported_automations(line: Vec<u8>) -> Failure {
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

fn read(client: &impl Wire, command: Command, out: &mut Output<impl Write>) -> Result<(), Failure> {
    let host = versions::connect(client, &command)?;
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
        Command::Help(_) => unreachable!("help is handled before connecting"),
    }
}

fn run() -> Result<(), Failure> {
    let mut args = args::parse(
        env::args_os().skip(1),
        env::var_os("PLAIT_THREAD_ID"),
        env::var_os("PLAIT_RUN").is_some(),
    )?;
    let mut out = Output {
        writer: io::stdout().lock(),
        json: args.json,
    };
    if let Command::Help(usage) = args.command {
        out.writer.write_all(usage.as_bytes())?;
        return Ok(());
    }
    preflight(&mut args.command)?;
    let client = Client::local(args.socket).map_err(|error| match error {
        plait_client::host::Error::Protocol(message) => Failure::usage(message),
        other => other.into(),
    })?;
    if let Err(error) = read(&client, args.command, &mut out) {
        if out.json
            && let Some(line) = &error.line
        {
            out.writer.write_all(line)?;
        }
        return Err(error);
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("plait: {}", error.message);
            ExitCode::from(error.code)
        }
    }
}
