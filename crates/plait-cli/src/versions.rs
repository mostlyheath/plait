use crate::wire::{HostFrame, Wire};
use crate::{
    Failure,
    args::Command,
    output::{invalid_request, unpack},
};
use plait_client::host::release::verified_info;
use plait_protocol::host::{
    PROTOCOL_VERSION, Request, Status,
    release::{self, HostInfo},
};

pub struct Negotiated {
    pub version: u32,
    pub info: Option<HostInfo>,
    pub status: Option<HostFrame<Status>>,
}

impl Negotiated {
    pub fn pins(&self) -> bool {
        self.info.as_ref().is_some_and(HostInfo::thread_pins)
    }

    pub fn agents(&self) -> bool {
        self.info.as_ref().is_some_and(HostInfo::thread_agents)
    }
}

pub fn status(version: u32) -> Request {
    Request::Status {
        protocol_version: (version > 1).then_some(version),
    }
}

fn is_versionless(command: &Command) -> bool {
    matches!(
        command,
        Command::Automations | Command::Automation(_) | Command::AutomationRun { .. }
    )
}

pub fn connect(client: &impl Wire, command: &Command) -> Result<Negotiated, Failure> {
    let info = client.read_reply(&release::Request::HostInfo)?;
    let negotiated = if invalid_request(&info) {
        legacy(client)?
    } else {
        let (info, _) = unpack(info)?;
        let info = verified_info(info)?;
        let version = PROTOCOL_VERSION.min(info.protocol_max);
        if version < info.protocol_min && !is_versionless(command) {
            return Err(Failure::new(
                5,
                format!(
                    "Host requires protocol {} or newer; plait supports up to {PROTOCOL_VERSION}.",
                    info.protocol_min
                ),
            ));
        }
        Negotiated {
            version,
            info: Some(info),
            status: None,
        }
    };
    match command {
        Command::Threads { all: true, .. } if negotiated.version < 3 => {
            Err(Failure::new(5, "threads --all requires host protocol 3."))
        }
        Command::Send { queue: true, .. } if negotiated.version < 3 => {
            Err(Failure::new(5, "send --queue requires host protocol 3."))
        }
        Command::New { harness, mode, .. }
            if (harness.is_some() || mode.is_some()) && negotiated.version < 4 =>
        {
            Err(Failure::new(
                5,
                "new --harness and --mode require host protocol 4.",
            ))
        }
        Command::New {
            thinking: Some(_), ..
        } if negotiated.version < 3 => {
            Err(Failure::new(5, "new --thinking requires host protocol 3."))
        }
        cmd if is_versionless(cmd) => Ok(negotiated),
        _ if negotiated.version < 1 => {
            Err(Failure::new(5, "This command requires host protocol 1."))
        }
        _ => Ok(negotiated),
    }
}

fn legacy(client: &impl Wire) -> Result<Negotiated, Failure> {
    let mut version = PROTOCOL_VERSION;
    loop {
        let frame: HostFrame<Status> = client.read_reply(&status(version))?;
        if !invalid_request(&frame) {
            let (reply, line) = unpack(frame)?;
            if reply.protocol_version != version {
                return Err(Failure::new(
                    1,
                    "Host returned an unexpected status protocol version.",
                ));
            }
            return Ok(Negotiated {
                version,
                info: None,
                status: Some(HostFrame {
                    result: Ok(reply),
                    line,
                }),
            });
        }
        if version == 1 {
            return Err(Failure {
                line: Some(frame.line),
                ..Failure::new(5, "Host does not support protocol 1.")
            });
        }
        version -= 1;
    }
}
