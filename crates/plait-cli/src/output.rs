use std::io::{self, Write};

use crate::wire::HostFrame;
use plait_client::{automations::outcome_label, host::Error};
use plait_protocol::host::{
    ApprovalMode, Snapshot, Status, SubmitReply, ThreadSummary,
    automations::{Automation, Occurrence, Summary},
    harness::HarnessId,
    release::HostInfo,
};

#[derive(Debug)]
pub struct Failure {
    pub code: u8,
    pub message: String,
    pub line: Option<Vec<u8>>,
}

impl Failure {
    pub fn new(code: u8, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            line: None,
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(2, message)
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let code = match &error {
            Error::Transport(_) => 5,
            Error::RequestTooLarge => 2,
            Error::Protocol(_) => 1,
            Error::Rejected(error) => match error.code.as_str() {
                "invalid_request" => 2,
                "not_found" | "checkout_missing" => 3,
                "busy" | "conflict" | "resource_exhausted" => 4,
                "permission_denied" => 6,
                "model_unavailable" => 8,
                _ => 1,
            },
        };
        Self::new(code, error.to_string())
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::new(1, error.to_string())
    }
}

pub fn invalid_request<T>(frame: &HostFrame<T>) -> bool {
    matches!(&frame.result, Err(Error::Rejected(e)) if e.code == "invalid_request")
}

pub fn unpack<T>(frame: HostFrame<T>) -> Result<(T, Vec<u8>), Failure> {
    match frame.result {
        Ok(value) => Ok((value, frame.line)),
        Err(error) => {
            let rejected = matches!(error, Error::Rejected(_));
            let mut failure = Failure::from(error);
            failure.line = rejected.then_some(frame.line);
            Err(failure)
        }
    }
}

pub struct Output<W> {
    pub writer: W,
    pub json: bool,
}

impl<W: Write> Output<W> {
    pub fn reply<T>(
        &mut self,
        frame: HostFrame<T>,
        human: impl FnOnce(&mut W, &T) -> io::Result<()>,
    ) -> Result<(), Failure> {
        let (value, line) = unpack(frame)?;
        self.write_confirmed(&value, &line, human)?;
        Ok(())
    }

    pub fn write_confirmed<T>(
        &mut self,
        value: &T,
        line: &[u8],
        human: impl FnOnce(&mut W, &T) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.json {
            self.writer.write_all(line)?;
            self.writer.flush()?;
        } else {
            human(&mut self.writer, value)?;
        }
        Ok(())
    }
}

// A saved name or message can contain control characters. Keep human summaries on one line.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

pub fn status(out: &mut impl Write, status: &Status, info: Option<&HostInfo>) -> io::Result<()> {
    if let Some(info) = info {
        writeln!(
            out,
            "Release {}",
            plain(info.release.as_deref().unwrap_or("(untagged)"))
        )?;
        writeln!(
            out,
            "Protocol {}–{} (using {})",
            info.protocol_min, info.protocol_max, status.protocol_version
        )?;
    } else {
        writeln!(out, "Protocol {}", status.protocol_version)?;
    }
    match &status.default_model {
        Some(model) => writeln!(
            out,
            "Default model {}/{}",
            plain(&model.provider),
            plain(&model.model_id)
        ),
        None => writeln!(out, "No default model"),
    }
}

pub fn threads(out: &mut impl Write, threads: &[ThreadSummary]) -> io::Result<()> {
    if threads.is_empty() {
        return writeln!(out, "No threads");
    }
    for thread in threads {
        writeln!(
            out,
            "{}  {}  {}  {}",
            plain(&thread.id),
            thread.status.label(),
            plain(&thread.checkout.to_string_lossy()),
            plain(thread.title.as_deref().unwrap_or_default())
        )?;
    }
    Ok(())
}

pub fn snapshot(out: &mut impl Write, thread: &Snapshot) -> io::Result<()> {
    writeln!(
        out,
        "{}  {}  {}",
        plain(&thread.id),
        thread.status.label(),
        plain(&thread.checkout.to_string_lossy())
    )?;
    if let Some(title) = &thread.title
        && !title.is_empty()
    {
        writeln!(out, "{}", plain(title))?;
    }
    if let Some(harness) = &thread.harness {
        writeln!(out, "Harness {}", harness.id.label())?;
        if let Some(mode) = &harness.mode {
            writeln!(out, "Mode {}", plain(mode))?;
        }
    }
    if thread
        .harness
        .as_ref()
        .is_none_or(|h| h.id == HarnessId::Pi)
    {
        let mode = match thread.approval_mode {
            Some(ApprovalMode::Auto) => "auto",
            _ => "ask",
        };
        writeln!(out, "Approval {mode}")?;
    }
    let latest = if thread.live_text.is_empty() {
        thread.messages.last().map(|message| message.text.as_str())
    } else {
        Some(thread.live_text.as_str())
    };
    if let Some(text) = latest.filter(|text| !text.is_empty()) {
        let mut chars = text.chars();
        let excerpt = chars.by_ref().take(160).collect::<String>();
        let ellipsis = if chars.next().is_some() { "…" } else { "" };
        writeln!(out, "{}{ellipsis}", plain(&excerpt))?;
    }
    if let Some(error) = &thread.error {
        writeln!(out, "{}", plain(&error.message))?;
    }
    Ok(())
}

pub fn created_thread(out: &mut impl Write, thread: &Snapshot) -> io::Result<()> {
    writeln!(
        out,
        "{}  {}  {}",
        plain(&thread.id),
        thread.status.label(),
        plain(&thread.checkout.to_string_lossy())
    )?;
    writeln!(
        out,
        "Model {}/{}",
        plain(&thread.model.provider),
        plain(&thread.model.model_id)
    )?;
    if let Some(harness) = &thread.harness {
        writeln!(out, "Harness {}", harness.id.label())?;
        if let Some(mode) = &harness.mode {
            writeln!(out, "Mode {}", plain(mode))?;
        }
    }
    Ok(())
}

pub fn stopped_thread(out: &mut impl Write, thread: &Snapshot) -> io::Result<()> {
    writeln!(
        out,
        "{}  {}  {}",
        plain(&thread.id),
        thread.status.label(),
        plain(&thread.checkout.to_string_lossy())
    )?;
    if let Some(title) = &thread.title
        && !title.is_empty()
    {
        writeln!(out, "{}", plain(title))?;
    }
    if let Some(harness) = &thread.harness {
        writeln!(out, "Harness {}", harness.id.label())?;
        if let Some(mode) = &harness.mode {
            writeln!(out, "Mode {}", plain(mode))?;
        }
    }
    // Print only what the reply included; protocol 1 omits both harness and approval.
    if let Some(approval) = thread.approval_mode
        && thread
            .harness
            .as_ref()
            .is_none_or(|h| h.id == HarnessId::Pi)
    {
        let mode = match approval {
            ApprovalMode::Auto => "auto",
            ApprovalMode::Ask => "ask",
        };
        writeln!(out, "Approval {mode}")?;
    }
    Ok(())
}

pub fn submitted(out: &mut impl Write, reply: &SubmitReply) -> io::Result<()> {
    writeln!(
        out,
        "Accepted {} ({})",
        plain(&reply.thread_id),
        plain(&reply.request_id)
    )
}

pub fn automations(out: &mut impl Write, items: &[Summary]) -> io::Result<()> {
    if items.is_empty() {
        return writeln!(out, "No automations");
    }
    for item in items {
        writeln!(
            out,
            "{}  {:?}  {}",
            plain(&item.id),
            item.state,
            plain(&item.name)
        )?;
    }
    Ok(())
}

pub fn automation(out: &mut impl Write, item: &Automation) -> io::Result<()> {
    writeln!(
        out,
        "{}  {:?}  {}",
        plain(&item.id),
        item.state,
        plain(&item.definition.name)
    )?;
    writeln!(
        out,
        "Target {}",
        plain(&item.definition.target.path().to_string_lossy())
    )
}

pub fn occurrence(out: &mut impl Write, item: &Occurrence) -> io::Result<()> {
    let outcome = outcome_label(item.outcome);
    match item
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        Some(detail) => writeln!(
            out,
            "{}  {outcome}  {}",
            plain(&item.request_id),
            plain(detail)
        ),
        None => writeln!(out, "{}  {outcome}", plain(&item.request_id)),
    }
}
