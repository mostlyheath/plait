use std::{ffi::OsString, path::PathBuf};

use crate::Failure;

pub const HELP: &str = "\
Usage: plait [--socket PATH] COMMAND [--json]

  status                           Show host release, protocol and default model
  threads [--checkout PATH | --all] List threads in the current or selected checkout, or across checkouts
  show [THREAD]                    Show the current thread snapshot
  watch [THREAD] --json            Stream thread snapshots
  automations                      List automations
  automation show ID               Show an automation

For show and watch, THREAD defaults to PLAIT_THREAD_ID.
";

#[derive(Debug, PartialEq)]
pub enum Command {
    Help(&'static str),
    Status,
    Threads {
        checkout: Option<PathBuf>,
        all: bool,
    },
    Show(String),
    Watch(String),
    Automations,
    Automation(String),
}

pub struct Args {
    pub command: Command,
    pub socket: Option<PathBuf>,
    pub json: bool,
}

fn path_value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<PathBuf, Failure> {
    args.next()
        .filter(|s| !s.is_empty() && !s.as_encoded_bytes().starts_with(b"--"))
        .map(PathBuf::from)
        .ok_or_else(|| Failure::usage(format!("{flag} requires a path.")))
}

// Classify the command before validating its options. Runs can name commands
// whose options this version cannot execute, and help never needs a host.
fn command_words(args: &[OsString]) -> impl Iterator<Item = &str> {
    let mut args = args.iter();
    std::iter::from_fn(move || {
        loop {
            match args.next()?.to_str() {
                Some("--socket" | "--checkout") => {
                    args.next();
                }
                Some(word) if !word.is_empty() && !word.starts_with('-') => return Some(word),
                _ => {}
            }
        }
    })
}

fn help(command: Option<&str>, subcommand: Option<&str>) -> Result<&'static str, Failure> {
    Ok(match command {
        None => HELP,
        Some("status") => "Usage: plait status [--json]\n",
        Some("threads") => "Usage: plait threads [--checkout PATH | --all] [--json]\n",
        Some("show") => "Usage: plait show [THREAD] [--json]\n",
        Some("watch") => "Usage: plait watch [THREAD] --json\n",
        Some("automations") => "Usage: plait automations [--json]\n",
        Some("automation") => match subcommand {
            Some("show") => "Usage: plait automation show ID [--json]\n",
            Some("run") => "Usage: plait automation run ID [--click-id ID] [--json] (planned)\n",
            None => "Usage: plait automation show ID [--json]\n",
            _ => {
                return Err(Failure::usage(
                    "Unknown automation command. See plait --help.",
                ));
            }
        },
        Some("new") => {
            "Usage: plait new [--checkout PATH] [--harness ID] [--model PROVIDER/MODEL] [--mode ID] [--thinking LEVEL] [--json] (planned)\n"
        }
        Some("send") => "Usage: plait send THREAD [TEXT | -] [--queue] [--json] (planned)\n",
        Some("stop") => "Usage: plait stop THREAD [--json] (planned)\n",
        _ => return Err(Failure::usage("Unknown command. See plait --help.")),
    })
}

pub fn parse(
    args: impl Iterator<Item = OsString>,
    current_thread: Option<OsString>,
    in_run: bool,
) -> Result<Args, Failure> {
    let args: Vec<_> = args.collect();
    let (name, subcommand) = {
        let mut names = command_words(&args);
        (names.next(), names.next())
    };
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Args {
            command: Command::Help(help(name, subcommand)?),
            socket: None,
            json: false,
        });
    }
    if in_run
        && name.is_some()
        && !matches!(
            name,
            Some("status" | "threads" | "show" | "watch" | "automations")
        )
    {
        return Err(Failure::new(6, "A run cannot start or stop work yet."));
    }
    let mut args = args.into_iter();
    let mut words = Vec::new();
    let (mut socket, mut checkout) = (None, None);
    let (mut json, mut all) = (false, false);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--socket") if socket.is_none() => {
                socket = Some(path_value(&mut args, "--socket")?)
            }
            Some("--checkout") if checkout.is_none() => {
                checkout = Some(path_value(&mut args, "--checkout")?)
            }
            Some("--json") if !json => json = true,
            Some("--all") if !all => all = true,
            Some(word) if !word.starts_with('-') && !word.is_empty() => words.push(word.to_owned()),
            _ => {
                return Err(Failure::usage(format!(
                    "Unexpected argument {}. See plait --help.",
                    arg.to_string_lossy()
                )));
            }
        }
    }
    let words: Vec<_> = words.iter().map(String::as_str).collect();
    let command = command(&words, all, checkout, json, current_thread)?;
    Ok(Args {
        command,
        socket,
        json,
    })
}

fn command(
    words: &[&str],
    all: bool,
    checkout: Option<PathBuf>,
    json: bool,
    current_thread: Option<OsString>,
) -> Result<Command, Failure> {
    if (all || checkout.is_some()) && words != ["threads"] {
        return Err(Failure::usage(
            "--all and --checkout apply to threads only.",
        ));
    }
    Ok(match words {
        ["status"] => Command::Status,
        ["threads"] if all && checkout.is_some() => {
            return Err(Failure::usage("Choose --all or --checkout PATH."));
        }
        ["threads"] => Command::Threads { checkout, all },
        ["watch"] | ["watch", _] if !json => return Err(Failure::usage("watch requires --json.")),
        ["show" | "watch"] | ["show" | "watch", _] => {
            let id = words
                .get(1)
                .copied()
                .or_else(|| current_thread.as_deref()?.to_str())
                .filter(|id| !id.is_empty())
                .ok_or_else(|| Failure::usage("Supply THREAD or set PLAIT_THREAD_ID."))?;
            if words[0] == "show" {
                Command::Show(id.into())
            } else {
                Command::Watch(id.into())
            }
        }
        ["automations"] => Command::Automations,
        ["automation", "show", id] => Command::Automation((*id).into()),
        _ => {
            return Err(Failure::usage(
                "Expected a plait command. See plait --help.",
            ));
        }
    })
}
