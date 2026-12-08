use std::{
    fmt::Write as _,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    args::{self, Command, Message},
    output::{self, Failure, Output},
    versions,
    wire::Wire,
};
use plait_client::host::{Error, check_request_size, decode};
use plait_protocol::host::{
    ApprovalMode, ModelChoice, QueueMode, Request, SubmitReply, ThinkingLevel, ThreadReply,
    automations,
    harness::{self, HarnessId},
    valid_id,
};
use serde::{Serialize, de::DeserializeOwned};

pub struct Context<'a> {
    pub socket: &'a Path,
    pub json: bool,
    pub generated_id: Option<&'a str>,
}

pub struct NewThread {
    pub checkout: Option<PathBuf>,
    pub harness: Option<HarnessId>,
    pub model: Option<ModelChoice>,
    pub mode: Option<String>,
    pub thinking: Option<ThinkingLevel>,
    pub request_id: Option<String>,
}

pub struct SendMessage {
    pub thread: String,
    pub message: Message,
    pub queue: bool,
    pub request_id: Option<String>,
}

pub fn generate_id() -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "plait-{}-{time}-{}",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    )
}

fn flush_invalid_octal(out: &mut String, octal: &mut String) {
    if !octal.is_empty() {
        out.push_str("\"$(printf '");
        out.push_str(octal);
        out.push_str("')\"");
        octal.clear();
    }
}

// Quote raw bytes for POSIX sh without lossy UTF-8 conversion.
// Invalid UTF-8 bytes are always >= 0x80 (never newline, %, \, or '), so
// double-quoted octal printf substitutions preserve them verbatim.
fn shell_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "''".to_owned();
    }
    let safe = bytes.iter().all(|&byte| {
        byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'/' | b':' | b'@' | b'+' | b'=' | b','
            )
    });
    if safe {
        return std::str::from_utf8(bytes)
            .expect("safe shell bytes are ASCII")
            .to_owned();
    }
    let mut out = String::new();
    let mut invalid_octal = String::new();
    for chunk in bytes.utf8_chunks() {
        let valid = chunk.valid();
        if !valid.is_empty() {
            flush_invalid_octal(&mut out, &mut invalid_octal);
            out.push('\'');
            out.push_str(&valid.replace('\'', "'\\''"));
            out.push('\'');
        }
        for &byte in chunk.invalid() {
            let _ = write!(invalid_octal, "\\{byte:03o}");
        }
    }
    flush_invalid_octal(&mut out, &mut invalid_octal);
    out
}

fn shell_arg(value: &str) -> String {
    shell_bytes(value.as_bytes())
}

#[cfg(unix)]
fn shell_path(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    shell_bytes(path.as_os_str().as_bytes())
}

#[cfg(not(unix))]
fn shell_path(path: &Path) -> String {
    shell_arg(&path.to_string_lossy())
}

// Always name the exact socket used for the write so a pasted repeat cannot hit another host.
fn base_command(ctx: &Context<'_>) -> Vec<String> {
    vec![
        "plait".to_owned(),
        "--socket".into(),
        shell_path(ctx.socket),
    ]
}

fn repeat_new(
    ctx: &Context<'_>,
    checkout: Option<&Path>,
    harness: Option<HarnessId>,
    model: Option<&ModelChoice>,
    mode: Option<&str>,
    thinking: Option<ThinkingLevel>,
    request_id: &str,
) -> String {
    let mut parts = base_command(ctx);
    parts.push("new".into());
    if let Some(checkout) = checkout {
        parts.push("--checkout".into());
        parts.push(shell_path(checkout));
    }
    if let Some(harness) = harness {
        parts.push("--harness".into());
        parts.push(args::harness_name(harness).into());
    }
    if let Some(model) = model {
        parts.push("--model".into());
        parts.push(shell_arg(&format!("{}/{}", model.provider, model.model_id)));
    }
    if let Some(mode) = mode {
        parts.push("--mode".into());
        parts.push(shell_arg(mode));
    }
    if let Some(thinking) = thinking {
        parts.push("--thinking".into());
        parts.push(args::thinking_name(thinking).into());
    }
    parts.push("--request-id".into());
    parts.push(shell_arg(request_id));
    if ctx.json {
        parts.push("--json".into());
    }
    parts.join(" ")
}

fn repeat_send(
    ctx: &Context<'_>,
    thread: &str,
    text: &str,
    from_stdin: bool,
    queue: bool,
    request_id: &str,
) -> String {
    let mut parts = base_command(ctx);
    parts.push("send".into());
    parts.push(shell_arg(thread));
    if queue {
        parts.push("--queue".into());
    }
    parts.push("--request-id".into());
    parts.push(shell_arg(request_id));
    if ctx.json {
        parts.push("--json".into());
    }
    if from_stdin {
        parts.push("-".into());
    } else if text.starts_with('-') {
        parts.push("--".into());
        parts.push(shell_arg(text));
    } else {
        parts.push(shell_arg(text));
    }
    parts.join(" ")
}

fn repeat_automation_run(ctx: &Context<'_>, id: &str, click_id: &str) -> String {
    let mut parts = base_command(ctx);
    parts.push("automation".into());
    parts.push("run".into());
    parts.push(shell_arg(id));
    parts.push("--click-id".into());
    parts.push(shell_arg(click_id));
    if ctx.json {
        parts.push("--json".into());
    }
    parts.join(" ")
}

fn inspect_stop(ctx: &Context<'_>, thread: &str) -> String {
    let mut parts = base_command(ctx);
    parts.push("show".into());
    parts.push(shell_arg(thread));
    if ctx.json {
        parts.push("--json".into());
    }
    parts.join(" ")
}

pub enum Recovery {
    New {
        request_id: String,
        repeat: String,
        repeated: bool,
    },
    Send {
        request_id: String,
        repeat: String,
        from_stdin: bool,
        repeated: bool,
    },
    Stop {
        thread: String,
        show: String,
    },
    AutomationRun {
        click_id: String,
        repeat: String,
        repeated: bool,
    },
}

/// Build recovery guidance before protocol negotiation when the caller supplied
/// a request ID or click ID, so any pre-request failure preserves exit 7.
pub fn repeated_recovery(command: &Command, ctx: &Context<'_>) -> Option<Recovery> {
    match command {
        Command::New {
            checkout,
            harness,
            model,
            mode,
            thinking,
            request_id: Some(request_id),
        } => {
            let resolved_checkout = checkout.clone().or_else(|| std::env::current_dir().ok());
            Some(Recovery::New {
                repeat: repeat_new(
                    ctx,
                    resolved_checkout.as_deref(),
                    *harness,
                    model.as_ref(),
                    mode.as_deref(),
                    *thinking,
                    request_id,
                ),
                request_id: request_id.clone(),
                repeated: true,
            })
        }
        Command::Send {
            thread,
            message,
            queue,
            request_id: Some(request_id),
        } => {
            let (text, from_stdin) = match message {
                Message::Text(text) => (text.as_str(), false),
                Message::StdinText(text) => (text.as_str(), true),
                Message::Stdin => ("", true),
            };
            Some(Recovery::Send {
                repeat: repeat_send(ctx, thread, text, from_stdin, *queue, request_id),
                request_id: request_id.clone(),
                from_stdin,
                repeated: true,
            })
        }
        Command::AutomationRun {
            id,
            click_id: Some(click_id),
        } => Some(Recovery::AutomationRun {
            repeat: repeat_automation_run(ctx, id, click_id),
            click_id: click_id.clone(),
            repeated: true,
        }),
        _ => None,
    }
}

impl Recovery {
    fn is_repeated(&self) -> bool {
        matches!(
            self,
            Self::New { repeated: true, .. }
                | Self::Send { repeated: true, .. }
                | Self::AutomationRun { repeated: true, .. }
        )
    }

    fn format_unknown(&self, prefix: &str, reason: &str) -> String {
        match self {
            Self::New {
                request_id, repeat, ..
            }
            | Self::Send {
                request_id,
                repeat,
                from_stdin: false,
                ..
            } => format!("{prefix}: {reason}\nRequest ID: {request_id}\nRepeat: {repeat}"),
            Self::Send {
                request_id,
                repeat,
                from_stdin: true,
                ..
            } => format!(
                "{prefix}: {reason}\nRequest ID: {request_id}\nRepeat: {repeat}\nPipe the same message again."
            ),
            Self::AutomationRun {
                click_id, repeat, ..
            } => format!("{prefix}: {reason}\nClick ID: {click_id}\nRepeat: {repeat}"),
            Self::Stop { thread, show } => {
                format!(
                    "Outcome unknown for thread {thread}: {reason}\nDo not repeat stop; inspect with: {show}"
                )
            }
        }
    }

    fn unknown(&self, reason: &str, line: Option<Vec<u8>>) -> Failure {
        let prefix = if self.is_repeated() {
            "Outcome of the first attempt is still unknown"
        } else {
            "Outcome unknown"
        };
        Failure {
            code: 7,
            message: self.format_unknown(prefix, reason),
            line,
        }
    }

    pub fn still_unknown(&self, reason: &str, line: Option<Vec<u8>>) -> Failure {
        Failure {
            code: 7,
            message: self.format_unknown("Outcome of the first attempt is still unknown", reason),
            line,
        }
    }

    // On a repeated write, any host error leaves the first attempt's outcome
    // unknown, so keep exit 7 with the repeat line. That includes `busy`: the
    // host gives the same code for a drain and for a full queue, and during a
    // drain its reason already says to try again after the update.
    fn repeat_rejection(&self, code: &str, reason: &str, line: Vec<u8>) -> Option<Failure> {
        // An old host rejects `run_automation_now` as invalid; the caller's
        // list probe tells that apart before deciding the outcome is unknown.
        if code == "invalid_request" && matches!(self, Self::AutomationRun { .. }) {
            return None;
        }
        if self.is_repeated() {
            return Some(self.still_unknown(reason, Some(line)));
        }
        None
    }
}

/// Sends a state-changing request once and classifies any post-send failure,
/// `internal`, or unknown error code as exit 7 with recovery guidance.
fn send_write<T: DeserializeOwned>(
    client: &impl Wire,
    request: &impl Serialize,
    recovery: &Recovery,
    validate: impl FnOnce(&T) -> Result<(), &'static str>,
) -> Result<(T, Vec<u8>), Failure> {
    let pre_send = |error: Error| {
        if recovery.is_repeated() {
            recovery.still_unknown(&error.to_string(), None)
        } else {
            error.into()
        }
    };
    check_request_size(request).map_err(pre_send)?;
    let mut lines = client.lines(request).map_err(pre_send)?;
    // The request frame has been written to the host socket; every read or
    // validation failure from here on leaves the outcome unknown.
    let line = lines().map_err(|error| recovery.unknown(&error.to_string(), None))?;
    match decode::<T>(&line) {
        Ok(value) => match validate(&value) {
            Ok(()) => Ok((value, line)),
            Err(reason) => Err(recovery.unknown(reason, None)),
        },
        Err(Error::Rejected(error)) => {
            let detail = format!("{}: {}", error.code, error.message);
            if let Some(failure) = recovery.repeat_rejection(&error.code, &detail, line.clone()) {
                return Err(failure);
            }
            let code = match error.code.as_str() {
                "invalid_request" => 2,
                "not_found" | "checkout_missing" => 3,
                "busy" | "conflict" | "resource_exhausted" => 4,
                "permission_denied" => 6,
                "model_unavailable" => 8,
                // The host can turn an oversized reply into `internal` after committing.
                _ => return Err(recovery.unknown(&detail, Some(line))),
            };
            Err(Failure {
                code,
                message: detail,
                line: Some(line),
            })
        }
        Err(error) => Err(recovery.unknown(&error.to_string(), None)),
    }
}

fn resolve_model(
    client: &impl Wire,
    harness: HarnessId,
    host: &mut versions::Negotiated,
) -> Result<ModelChoice, Failure> {
    if harness == HarnessId::Pi {
        let frame = match host.status.take() {
            Some(frame) => frame,
            None => client.read_reply(&versions::status(host.version))?,
        };
        let (status, _) = output::unpack(frame)?;
        if status.protocol_version != host.version {
            return Err(Failure::new(
                1,
                "Host returned an unexpected status protocol version.",
            ));
        }
        return status.default_model.ok_or_else(|| {
            Failure::new(
                8,
                "No default model is configured. Pass --model PROVIDER/MODEL or set a default model.",
            )
        });
    }
    let frame = client.read_reply::<harness::Harnesses>(&harness::Request::Harnesses {
        protocol_version: host.version,
    })?;
    let (reply, _) = output::unpack(frame)?;
    let entry = reply
        .harnesses
        .into_iter()
        .find(|entry| entry.id == harness)
        .ok_or_else(|| {
            Failure::new(
                8,
                format!("{} is not available on this host.", harness.label()),
            )
        })?;
    if let Some(model) = entry.models.as_deref().and_then(|models| models.first()) {
        return Ok(model.choice());
    }
    let detail = entry
        .note
        .as_deref()
        .map(str::trim)
        .filter(|note| !note.is_empty())
        .map_or_else(
            || format!("{} lists no models.", harness.label()),
            |note| format!("{}: {note}", harness.label()),
        );
    Err(Failure::new(8, detail))
}

pub fn create_thread(
    client: &impl Wire,
    params: NewThread,
    host: &mut versions::Negotiated,
    ctx: &Context<'_>,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let repeated = params.request_id.is_some();
    let request_id = params
        .request_id
        .or_else(|| ctx.generated_id.map(str::to_owned))
        .unwrap_or_else(generate_id);
    let pre_recovery = repeated.then(|| {
        let checkout = params
            .checkout
            .clone()
            .or_else(|| std::env::current_dir().ok());
        Recovery::New {
            repeat: repeat_new(
                ctx,
                checkout.as_deref(),
                params.harness,
                params.model.as_ref(),
                params.mode.as_deref(),
                params.thinking,
                &request_id,
            ),
            request_id: request_id.clone(),
            repeated: true,
        }
    });
    let map_pre = |error: Failure| match &pre_recovery {
        Some(recovery) => recovery.still_unknown(&error.message, error.line),
        None => error,
    };
    let effective_harness = params.harness.unwrap_or(HarnessId::Pi);
    if effective_harness == HarnessId::Pi && params.mode.is_some() {
        return Err(map_pre(Failure::usage(
            "Pi threads use Plait's approval mode, not --mode.",
        )));
    }
    let checkout = match params.checkout {
        Some(path) => path,
        None => std::env::current_dir().map_err(|error| map_pre(error.into()))?,
    };
    let model = match params.model {
        Some(model) => model,
        None => resolve_model(client, effective_harness, host).map_err(map_pre)?,
    };
    let repeat = repeat_new(
        ctx,
        Some(&checkout),
        params.harness,
        Some(&model),
        params.mode.as_deref(),
        params.thinking,
        &request_id,
    );
    let recovery = Recovery::New {
        request_id: request_id.clone(),
        repeat,
        repeated,
    };
    let mut request = Request::create_thread(
        checkout,
        &model,
        request_id,
        params.thinking,
        effective_harness,
        host.version,
    )
    .with_mode(params.mode);
    // Keep the request at the negotiated version so hosts with a higher minimum accept it.
    if let Request::CreateThread {
        protocol_version, ..
    } = &mut request
    {
        *protocol_version = (host.version > 1).then_some(host.version);
    }
    let (reply, line) = send_write::<ThreadReply>(client, &request, &recovery, |reply| {
        if !valid_id(&reply.thread.id) {
            return Err("Host returned an invalid thread ID.");
        }
        if reply.thread.model != model {
            return Err("Host returned a thread with a different model.");
        }
        let actual_harness = reply
            .thread
            .harness
            .as_ref()
            .map_or(HarnessId::Pi, |h| h.id);
        if actual_harness != effective_harness {
            return Err("Host returned a thread with a different harness.");
        }
        Ok(())
    })?;
    out.write_confirmed(&reply.thread, &line, output::created_thread)?;
    Ok(())
}

pub fn send(
    client: &impl Wire,
    params: SendMessage,
    host: &versions::Negotiated,
    ctx: &Context<'_>,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let repeated = params.request_id.is_some();
    let request_id = params
        .request_id
        .or_else(|| ctx.generated_id.map(str::to_owned))
        .unwrap_or_else(generate_id);
    let (text, from_stdin) = match params.message {
        Message::Text(text) => (text, false),
        Message::StdinText(text) => (text, true),
        Message::Stdin => {
            let error = Failure::usage("Standard input was not loaded.");
            if repeated {
                let repeat = repeat_send(ctx, &params.thread, "", true, params.queue, &request_id);
                let recovery = Recovery::Send {
                    request_id,
                    repeat,
                    from_stdin: true,
                    repeated: true,
                };
                return Err(recovery.still_unknown(&error.message, None));
            }
            return Err(error);
        }
    };
    let repeat = repeat_send(
        ctx,
        &params.thread,
        &text,
        from_stdin,
        params.queue,
        &request_id,
    );
    let recovery = Recovery::Send {
        request_id: request_id.clone(),
        repeat,
        from_stdin,
        repeated,
    };
    if text.trim().is_empty() {
        let error = Failure::usage("Message text must not be empty.");
        return Err(if repeated {
            recovery.still_unknown(&error.message, None)
        } else {
            error
        });
    }
    let mut request = if params.queue {
        Request::submit_when_busy(
            params.thread.clone(),
            request_id.clone(),
            text,
            ApprovalMode::Ask,
            QueueMode::FollowUp,
        )
    } else {
        // Protocol 1 rejects the approval field and defaults to `ask`.
        let approval = (host.version >= 2).then_some(ApprovalMode::Ask);
        Request::submit(params.thread.clone(), request_id.clone(), text, approval)
    };
    if let Request::Submit {
        protocol_version, ..
    } = &mut request
    {
        *protocol_version = (host.version > 1).then_some(host.version);
    }
    let (reply, line) = send_write::<SubmitReply>(client, &request, &recovery, |reply| {
        if !reply.accepted
            || !valid_id(&reply.thread_id)
            || !valid_id(&reply.request_id)
            || reply.thread_id != params.thread
            || reply.request_id != request_id
        {
            return Err("Host acceptance did not match the submitted request.");
        }
        Ok(())
    })?;
    out.write_confirmed(&reply, &line, output::submitted)?;
    Ok(())
}

pub fn stop(
    client: &impl Wire,
    thread: String,
    host: &versions::Negotiated,
    ctx: &Context<'_>,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let recovery = Recovery::Stop {
        show: inspect_stop(ctx, &thread),
        thread: thread.clone(),
    };
    let request = Request::stop(thread.clone(), host.version);
    let (reply, line) = send_write::<ThreadReply>(client, &request, &recovery, |reply| {
        if !valid_id(&reply.thread.id) || reply.thread.id != thread {
            return Err("Host returned a different thread for stop.");
        }
        if reply.thread.status.busy() {
            return Err("Host returned a thread that is still running after stop.");
        }
        Ok(())
    })?;
    out.write_confirmed(&reply.thread, &line, output::stopped_thread)?;
    Ok(())
}

pub fn run_automation(
    client: &impl Wire,
    id: String,
    click_id: Option<String>,
    ctx: &Context<'_>,
    out: &mut Output<impl Write>,
) -> Result<(), Failure> {
    let repeated = click_id.is_some();
    let click_id = click_id
        .or_else(|| ctx.generated_id.map(str::to_owned))
        .unwrap_or_else(generate_id);
    let repeat = repeat_automation_run(ctx, &id, &click_id);
    let recovery = Recovery::AutomationRun {
        click_id: click_id.clone(),
        repeat,
        repeated,
    };
    let request = automations::Request::RunAutomationNow {
        id: id.clone(),
        request_id: click_id,
    };
    let result = send_write::<automations::RunNowReply>(client, &request, &recovery, |reply| {
        if !valid_id(&reply.occurrence.request_id) {
            return Err("Host returned an invalid occurrence receipt.");
        }
        if reply
            .occurrence
            .automation_id
            .as_deref()
            .is_some_and(|returned| !valid_id(returned) || returned != id)
        {
            return Err("Host returned a receipt for a different automation.");
        }
        Ok(())
    });
    match result {
        Ok((reply, line)) => {
            out.write_confirmed(&reply.occurrence, &line, output::occurrence)?;
            Ok(())
        }
        Err(Failure {
            code: 2,
            message,
            line: Some(line),
        }) => {
            // A rejected run needs the versionless list probe to distinguish old hosts from bad IDs.
            let probe = client
                .read_reply::<serde::de::IgnoredAny>(&automations::Request::ListAutomations)?;
            if output::invalid_request(&probe) {
                return Err(crate::unsupported_automations(line));
            }
            output::unpack(probe)?;
            if repeated {
                return Err(recovery.still_unknown(&message, Some(line)));
            }
            Err(Failure {
                code: 2,
                message,
                line: Some(line),
            })
        }
        Err(failure) => Err(failure),
    }
}
