use std::{ffi::OsString, path::PathBuf};

use crate::Failure;
use plait_protocol::host::{ModelChoice, ThinkingLevel, harness::HarnessId, valid_id};

pub const HELP: &str = "\
Usage: plait [--socket PATH] COMMAND [--json]

  status                           Show host release, protocol and default model
  threads [--checkout PATH | --all] List threads in the current or selected checkout, or across checkouts
  show [THREAD]                    Show the current thread snapshot
  watch [THREAD] --json            Stream thread snapshots
  new [--checkout PATH] [--harness ID] [--model PROVIDER/MODEL] [--mode ID] [--thinking LEVEL] [--request-id ID]
                                   Create a thread without starting a run
  send THREAD [TEXT | -] [--queue] [--request-id ID]
                                   Send a message to a thread (use - for standard input)
  stop THREAD                      Stop an active run and discard queued messages
  automations                      List automations
  automation show ID               Show an automation
  automation run ID [--click-id ID] Run an automation now

For show and watch, THREAD defaults to PLAIT_THREAD_ID.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    /// Message text supplied directly as an argument.
    Text(String),
    /// `-` was passed; standard input has not been read yet.
    Stdin,
    /// `-` was passed and standard input was loaded during preflight.
    StdinText(String),
}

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
    New {
        checkout: Option<PathBuf>,
        harness: Option<HarnessId>,
        model: Option<ModelChoice>,
        mode: Option<String>,
        thinking: Option<ThinkingLevel>,
        request_id: Option<String>,
    },
    Send {
        thread: String,
        message: Message,
        queue: bool,
        request_id: Option<String>,
    },
    Stop(String),
    Automations,
    Automation(String),
    AutomationRun {
        id: String,
        click_id: Option<String>,
    },
}

pub struct Args {
    pub command: Command,
    pub socket: Option<PathBuf>,
    pub json: bool,
}

pub fn harness_name(id: HarnessId) -> &'static str {
    match id {
        HarnessId::Pi => "pi",
        HarnessId::Codex => "codex",
        HarnessId::Claude => "claude",
        HarnessId::Other => "other",
    }
}

pub fn thinking_name(level: ThinkingLevel) -> &'static str {
    match level {
        ThinkingLevel::Off => "off",
        ThinkingLevel::Minimal => "minimal",
        ThinkingLevel::Low => "low",
        ThinkingLevel::Medium => "medium",
        ThinkingLevel::High => "high",
        ThinkingLevel::Xhigh => "xhigh",
        ThinkingLevel::Max => "max",
    }
}

fn path_value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<PathBuf, Failure> {
    args.next()
        .filter(|s| !s.is_empty() && !s.as_encoded_bytes().starts_with(b"--"))
        .map(PathBuf::from)
        .ok_or_else(|| Failure::usage(format!("{flag} requires a path.")))
}

fn string_value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<String, Failure> {
    let value = args
        .next()
        .ok_or_else(|| Failure::usage(format!("{flag} requires a value.")))?;
    let value = value
        .into_string()
        .map_err(|_| Failure::usage(format!("{flag} must be valid UTF-8.")))?;
    if value.is_empty() || value.starts_with("--") {
        return Err(Failure::usage(format!("{flag} requires a value.")));
    }
    Ok(value)
}

fn parse_harness(value: &str) -> Result<HarnessId, Failure> {
    match value {
        "pi" => Ok(HarnessId::Pi),
        "codex" => Ok(HarnessId::Codex),
        "claude" => Ok(HarnessId::Claude),
        _ => Err(Failure::usage(format!(
            "Unknown harness '{value}'. Expected pi, codex, or claude."
        ))),
    }
}

fn parse_model(value: &str) -> Result<ModelChoice, Failure> {
    let Some((provider, model_id)) = value.split_once('/') else {
        return Err(Failure::usage("--model must be PROVIDER/MODEL."));
    };
    if provider.is_empty() || model_id.is_empty() {
        return Err(Failure::usage("--model must be PROVIDER/MODEL."));
    }
    Ok(ModelChoice {
        provider: provider.to_owned(),
        model_id: model_id.to_owned(),
    })
}

fn parse_thinking(value: &str) -> Result<ThinkingLevel, Failure> {
    match value {
        "off" => Ok(ThinkingLevel::Off),
        "minimal" => Ok(ThinkingLevel::Minimal),
        "low" => Ok(ThinkingLevel::Low),
        "medium" => Ok(ThinkingLevel::Medium),
        "high" => Ok(ThinkingLevel::High),
        "xhigh" => Ok(ThinkingLevel::Xhigh),
        "max" => Ok(ThinkingLevel::Max),
        _ => Err(Failure::usage(format!(
            "Unknown thinking level '{value}'. Expected off, minimal, low, medium, high, xhigh, or max."
        ))),
    }
}

fn parse_id(value: String, flag: &str) -> Result<String, Failure> {
    if !valid_id(&value) {
        return Err(Failure::usage(format!(
            "{flag} must be 1–128 ASCII letters, digits, hyphens, or underscores."
        )));
    }
    Ok(value)
}

// Classify the command before validating its options. Runs can name commands
// whose options this version cannot execute, and help never needs a host.
fn command_words(args: &[OsString]) -> impl Iterator<Item = &str> {
    let mut args = args.iter();
    let mut after_double_dash = false;
    std::iter::from_fn(move || {
        loop {
            let next = args.next()?;
            let Some(next) = next.to_str() else {
                continue;
            };
            if after_double_dash {
                if !next.is_empty() {
                    return Some(next);
                }
                continue;
            }
            match next {
                "--" => after_double_dash = true,
                "--socket" | "--checkout" | "--harness" | "--model" | "--mode" | "--thinking"
                | "--request-id" | "--click-id" => {
                    args.next();
                }
                word if !word.is_empty() && !word.starts_with('-') => return Some(word),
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
        Some("new") => {
            "Usage: plait new [--checkout PATH] [--harness ID] [--model PROVIDER/MODEL] [--mode ID] [--thinking LEVEL] [--request-id ID] [--json]\n"
        }
        Some("send") => {
            "Usage: plait send THREAD [TEXT | -] [--queue] [--request-id ID] [--json]\n"
        }
        Some("stop") => "Usage: plait stop THREAD [--json]\n",
        Some("automations") => "Usage: plait automations [--json]\n",
        Some("automation") => match subcommand {
            Some("show") => "Usage: plait automation show ID [--json]\n",
            Some("run") => "Usage: plait automation run ID [--click-id ID] [--json]\n",
            None => {
                "Usage: plait automation show ID [--json]\n       plait automation run ID [--click-id ID] [--json]\n"
            }
            _ => {
                return Err(Failure::usage(
                    "Unknown automation command. See plait --help.",
                ));
            }
        },
        _ => return Err(Failure::usage("Unknown command. See plait --help.")),
    })
}

#[derive(Default)]
struct Options {
    socket: Option<PathBuf>,
    checkout: Option<PathBuf>,
    harness: Option<HarnessId>,
    model: Option<ModelChoice>,
    mode: Option<String>,
    thinking: Option<ThinkingLevel>,
    request_id: Option<String>,
    click_id: Option<String>,
    json: bool,
    all: bool,
    queue: bool,
}

enum Token {
    Word(String),
    Stdin,
    Literal(String),
}

impl Token {
    fn as_word(&self) -> Option<&str> {
        match self {
            Self::Word(word) => Some(word.as_str()),
            Self::Stdin | Self::Literal(_) => None,
        }
    }

    fn as_text(&self) -> Option<&str> {
        match self {
            Self::Word(word) | Self::Literal(word) => Some(word.as_str()),
            Self::Stdin => None,
        }
    }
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
    if args
        .iter()
        .take_while(|arg| *arg != "--")
        .any(|arg| arg == "--help" || arg == "-h")
    {
        return Ok(Args {
            command: Command::Help(help(name, subcommand)?),
            socket: None,
            json: false,
        });
    }
    if in_run
        && name.is_some()
        && !matches!(
            (name, subcommand),
            (
                Some("status" | "threads" | "show" | "watch" | "automations"),
                _
            )
        )
    {
        return Err(Failure::new(6, "A run cannot start or stop work yet."));
    }
    let mut args = args.into_iter();
    let mut tokens = Vec::new();
    let mut opts = Options::default();
    let mut after_double_dash = false;
    while let Some(arg) = args.next() {
        if after_double_dash {
            let value = arg
                .into_string()
                .map_err(|_| Failure::usage("Arguments must be valid UTF-8."))?;
            tokens.push(Token::Literal(value));
            continue;
        }
        match arg.to_str() {
            Some("--") => after_double_dash = true,
            Some("-") => tokens.push(Token::Stdin),
            Some("--socket") if opts.socket.is_none() => {
                opts.socket = Some(path_value(&mut args, "--socket")?);
            }
            Some("--checkout") if opts.checkout.is_none() => {
                opts.checkout = Some(path_value(&mut args, "--checkout")?);
            }
            Some("--harness") if opts.harness.is_none() => {
                let value = string_value(&mut args, "--harness")?;
                opts.harness = Some(parse_harness(&value)?);
            }
            Some("--model") if opts.model.is_none() => {
                let value = string_value(&mut args, "--model")?;
                opts.model = Some(parse_model(&value)?);
            }
            Some("--mode") if opts.mode.is_none() => {
                opts.mode = Some(string_value(&mut args, "--mode")?);
            }
            Some("--thinking") if opts.thinking.is_none() => {
                let value = string_value(&mut args, "--thinking")?;
                opts.thinking = Some(parse_thinking(&value)?);
            }
            Some("--request-id") if opts.request_id.is_none() => {
                let value = string_value(&mut args, "--request-id")?;
                opts.request_id = Some(parse_id(value, "--request-id")?);
            }
            Some("--click-id") if opts.click_id.is_none() => {
                let value = string_value(&mut args, "--click-id")?;
                opts.click_id = Some(parse_id(value, "--click-id")?);
            }
            Some("--json") if !opts.json => opts.json = true,
            Some("--all") if !opts.all => opts.all = true,
            Some("--queue") if !opts.queue => opts.queue = true,
            Some(word) if !word.starts_with('-') && !word.is_empty() => {
                tokens.push(Token::Word(word.to_owned()));
            }
            _ => {
                return Err(Failure::usage(format!(
                    "Unexpected argument {}. See plait --help.",
                    arg.to_string_lossy()
                )));
            }
        }
    }
    let socket = opts.socket.take();
    let json = opts.json;
    let command = build_command(tokens, opts, current_thread)?;
    Ok(Args {
        command,
        socket,
        json,
    })
}

fn reject_options(opts: &Options, command: &str, allowed: &[&str]) -> Result<(), Failure> {
    let used = [
        (opts.all, "--all"),
        (opts.checkout.is_some(), "--checkout"),
        (opts.harness.is_some(), "--harness"),
        (opts.model.is_some(), "--model"),
        (opts.mode.is_some(), "--mode"),
        (opts.thinking.is_some(), "--thinking"),
        (opts.queue, "--queue"),
        (opts.request_id.is_some(), "--request-id"),
        (opts.click_id.is_some(), "--click-id"),
    ];
    for (present, flag) in used {
        if present && !allowed.contains(&flag) {
            return Err(Failure::usage(format!(
                "{flag} does not apply to {command}."
            )));
        }
    }
    Ok(())
}

fn build_command(
    tokens: Vec<Token>,
    opts: Options,
    current_thread: Option<OsString>,
) -> Result<Command, Failure> {
    let Some(first) = tokens.first().and_then(Token::as_word) else {
        return Err(Failure::usage(
            "Expected a plait command. See plait --help.",
        ));
    };
    match first {
        "status" if tokens.len() == 1 => {
            reject_options(&opts, "status", &[])?;
            Ok(Command::Status)
        }
        "threads" if tokens.len() == 1 => {
            reject_options(&opts, "threads", &["--all", "--checkout"])?;
            if opts.all && opts.checkout.is_some() {
                return Err(Failure::usage("Choose --all or --checkout PATH."));
            }
            Ok(Command::Threads {
                checkout: opts.checkout,
                all: opts.all,
            })
        }
        "show" | "watch" if tokens.len() <= 2 => {
            reject_options(&opts, first, &[])?;
            if first == "watch" && !opts.json {
                return Err(Failure::usage("watch requires --json."));
            }
            let explicit = match tokens.get(1) {
                Some(token) => Some(
                    token
                        .as_text()
                        .filter(|id| !id.is_empty())
                        .ok_or_else(|| Failure::usage("Supply THREAD or set PLAIT_THREAD_ID."))?,
                ),
                None => None,
            };
            let id = explicit
                .or_else(|| current_thread.as_deref()?.to_str())
                .filter(|id| !id.is_empty())
                .ok_or_else(|| Failure::usage("Supply THREAD or set PLAIT_THREAD_ID."))?;
            if first == "show" {
                Ok(Command::Show(id.into()))
            } else {
                Ok(Command::Watch(id.into()))
            }
        }
        "new" if tokens.len() == 1 => {
            reject_options(
                &opts,
                "new",
                &[
                    "--checkout",
                    "--harness",
                    "--model",
                    "--mode",
                    "--thinking",
                    "--request-id",
                ],
            )?;
            Ok(Command::New {
                checkout: opts.checkout,
                harness: opts.harness,
                model: opts.model,
                mode: opts.mode,
                thinking: opts.thinking,
                request_id: opts.request_id,
            })
        }
        "send" => {
            reject_options(&opts, "send", &["--queue", "--request-id"])?;
            let mut iter = tokens.into_iter().skip(1);
            let Some(thread) = iter.next().and_then(|token| match token {
                Token::Word(value) | Token::Literal(value) if !value.is_empty() => Some(value),
                _ => None,
            }) else {
                return Err(Failure::usage(
                    "Usage: plait send THREAD [TEXT | -] [--queue] [--request-id ID]",
                ));
            };
            let Some(message_token) = iter.next() else {
                return Err(Failure::usage(
                    "Supply message text or - to read from standard input.",
                ));
            };
            if iter.next().is_some() {
                return Err(Failure::usage(
                    "Too many arguments for send. See plait send --help.",
                ));
            }
            let message = match message_token {
                Token::Stdin => Message::Stdin,
                Token::Word(text) | Token::Literal(text) => {
                    if text.trim().is_empty() {
                        return Err(Failure::usage("Message text must not be empty."));
                    }
                    Message::Text(text)
                }
            };
            Ok(Command::Send {
                thread,
                message,
                queue: opts.queue,
                request_id: opts.request_id,
            })
        }
        "stop" if tokens.len() == 2 => {
            reject_options(&opts, "stop", &[])?;
            let thread = tokens[1]
                .as_text()
                .filter(|id| !id.is_empty())
                .ok_or_else(|| Failure::usage("Usage: plait stop THREAD"))?;
            Ok(Command::Stop(thread.into()))
        }
        "automations" if tokens.len() == 1 => {
            reject_options(&opts, "automations", &[])?;
            Ok(Command::Automations)
        }
        "automation" => {
            let sub = tokens.get(1).and_then(Token::as_word);
            match (sub, tokens.len()) {
                (Some("show"), 3) => {
                    reject_options(&opts, "automation show", &[])?;
                    let id = tokens[2]
                        .as_text()
                        .filter(|id| !id.is_empty())
                        .ok_or_else(|| Failure::usage("Usage: plait automation show ID"))?;
                    Ok(Command::Automation(id.into()))
                }
                (Some("run"), 3) => {
                    reject_options(&opts, "automation run", &["--click-id"])?;
                    let id = tokens[2]
                        .as_text()
                        .filter(|id| !id.is_empty())
                        .ok_or_else(|| {
                            Failure::usage("Usage: plait automation run ID [--click-id ID]")
                        })?;
                    Ok(Command::AutomationRun {
                        id: id.into(),
                        click_id: opts.click_id,
                    })
                }
                _ => Err(Failure::usage(
                    "Expected automation show ID or automation run ID. See plait automation --help.",
                )),
            }
        }
        _ => Err(Failure::usage(
            "Expected a plait command. See plait --help.",
        )),
    }
}
