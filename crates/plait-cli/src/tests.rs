use super::*;
use plait_client::host::Error;
use plait_protocol::host::ThinkingLevel;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::VecDeque, ffi::OsString, io::Cursor};

fn parse(words: &[&str], thread: Option<&str>) -> Result<args::Args, Failure> {
    args::parse(
        words.iter().map(OsString::from),
        thread.map(OsString::from),
        false,
    )
}

fn parse_in_run(words: &[&str], thread: Option<&str>) -> Result<args::Args, Failure> {
    args::parse(
        words.iter().map(OsString::from),
        thread.map(OsString::from),
        true,
    )
}

#[test]
fn parses_flags_and_commands() {
    let args = parse(
        &[
            "--socket",
            "/s",
            "threads",
            "--json",
            "--checkout",
            "some folder",
        ],
        None,
    )
    .unwrap();
    assert_eq!(args.socket.as_deref(), Some(Path::new("/s")));
    assert!(args.json);
    assert_eq!(
        args.command,
        Command::Threads {
            checkout: Some("some folder".into()),
            all: false
        }
    );
    assert_eq!(
        parse(&["watch", "--json"], Some("env")).unwrap().command,
        Command::Watch("env".into())
    );
    assert_eq!(
        parse(&["show", "id"], Some("env")).unwrap().command,
        Command::Show("id".into())
    );
    assert_eq!(
        parse(&["show", "--json"], Some("env")).unwrap().command,
        Command::Show("env".into())
    );
    assert_eq!(
        parse(
            &[
                "new",
                "--checkout",
                "/repo",
                "--harness",
                "codex",
                "--model",
                "codex/gpt-5/fast",
                "--mode",
                "ask",
                "--thinking",
                "high",
                "--request-id",
                "req_1-a",
            ],
            None,
        )
        .unwrap()
        .command,
        Command::New {
            checkout: Some(PathBuf::from("/repo")),
            harness: Some(HarnessId::Codex),
            model: Some(ModelChoice {
                provider: "codex".into(),
                model_id: "gpt-5/fast".into(),
            }),
            mode: Some("ask".into()),
            thinking: Some(ThinkingLevel::High),
            request_id: Some("req_1-a".into()),
        }
    );
    assert_eq!(
        parse(&["send", "t1", "hello world"], None).unwrap().command,
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hello world".into()),
            queue: false,
            request_id: None,
        }
    );
    assert_eq!(
        parse(&["send", "t1", "-", "--queue", "--request-id", "r1"], None)
            .unwrap()
            .command,
        Command::Send {
            thread: "t1".into(),
            message: Message::Stdin,
            queue: true,
            request_id: Some("r1".into()),
        }
    );
    assert_eq!(
        parse(&["send", "t1", "--", "--help"], None)
            .unwrap()
            .command,
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("--help".into()),
            queue: false,
            request_id: None,
        }
    );
    assert_eq!(
        parse(&["stop", "t1"], None).unwrap().command,
        Command::Stop("t1".into())
    );
    assert_eq!(
        parse(&["automation", "run", "a1", "--click-id", "click-1"], None)
            .unwrap()
            .command,
        Command::AutomationRun {
            id: "a1".into(),
            click_id: Some("click-1".into()),
        }
    );
    for words in [
        vec![],
        vec!["watch", "id"],
        vec!["show"],
        vec!["send", "id"],
        vec!["send", "id", "   "],
        vec!["send", "-", "hello"],
        vec!["send", "id", "a", "b"],
        vec!["stop"],
        vec!["stop", "a", "b"],
        vec!["automation", "run"],
        vec!["automation", "show"],
        vec!["nope", "--help"],
        vec!["threads", "--all", "--checkout", "/repo"],
        vec!["status", "--all"],
        vec!["threads", "--checkout", "--all"],
        vec!["--socket"],
        vec!["show", "a", "b"],
        vec!["new", "--harness", "unknown"],
        vec!["new", "--model", "missing-slash"],
        vec!["new", "--model", "/model"],
        vec!["new", "--model", "provider/"],
        vec!["new", "--thinking", "turbo"],
        vec!["new", "--request-id", "bad id!"],
        vec!["new", "--queue"],
        vec!["new", "--click-id", "c1"],
        vec!["send", "id", "hi", "--model", "p/m"],
        vec!["send", "id", "hi", "--click-id", "c1"],
        vec!["stop", "id", "--queue"],
        vec!["automation", "run", "a1", "--click-id", "bad id!"],
        vec!["automation", "run", "a1", "--request-id", "r1"],
        vec!["automation", "show", "a1", "--click-id", "c1"],
    ] {
        assert_eq!(parse(&words, None).err().unwrap().code, 2, "{words:?}");
    }
}

#[test]
fn help_describes_write_commands_and_in_run_refuses_writes_before_host_contact() {
    for words in [
        vec!["--help"],
        vec!["new", "--help"],
        vec!["send", "--help"],
        vec!["stop", "--help"],
        vec!["automation", "run", "--help"],
    ] {
        let Command::Help(text) = parse(&words, None).unwrap().command else {
            panic!("expected help for {words:?}");
        };
        assert!(!text.contains("(planned)"), "{words:?}: {text}");
    }
    let Command::Help(top) = parse(&["--help"], None).unwrap().command else {
        panic!("expected top-level help");
    };
    for name in ["new ", "send ", "stop ", "automation run "] {
        assert!(top.contains(name), "missing {name} in HELP");
    }

    for words in [
        vec!["new"],
        vec!["new", "--model", "p/m", "--checkout", "/repo"],
        vec!["send", "t1", "hello"],
        vec!["send", "t1", "-", "--queue"],
        vec!["stop", "t1"],
        vec!["automation", "run", "a1"],
        vec!["--click-id", "c1", "automation", "run", "a1"],
    ] {
        let err = parse_in_run(&words, Some("t1")).err().unwrap();
        assert_eq!(err.code, 6, "{words:?}");
        assert!(err.message.contains("start or stop work"), "{words:?}");
    }
    for words in [
        vec!["status"],
        vec!["threads"],
        vec!["show"],
        vec!["watch", "--json"],
        vec!["automations"],
        vec!["new", "--help"],
    ] {
        assert!(parse_in_run(&words, Some("t1")).is_ok(), "{words:?}");
    }
    // The contract's run list has `automations` but not `automation show`.
    assert!(matches!(
        parse_in_run(&["automation", "show", "a1"], Some("t1")),
        Err(failure) if failure.code == 6
    ));
}

#[test]
fn preflight_reads_stdin_and_rejects_oversized_or_invalid_messages_before_sending() {
    let mut cmd = parse(&["send", "t1", "-"], None).unwrap().command;
    preflight(&mut cmd, Cursor::new(b"hello from stdin\n")).unwrap();
    assert_eq!(
        cmd,
        Command::Send {
            thread: "t1".into(),
            message: Message::StdinText("hello from stdin\n".into()),
            queue: false,
            request_id: None,
        }
    );

    let mut empty = parse(&["send", "t1", "-"], None).unwrap().command;
    assert_eq!(
        preflight(&mut empty, Cursor::new(b"   \n\t"))
            .unwrap_err()
            .code,
        2
    );

    let mut bad_utf8 = parse(&["send", "t1", "-"], None).unwrap().command;
    assert_eq!(
        preflight(&mut bad_utf8, Cursor::new([0xff, 0xfe]))
            .unwrap_err()
            .code,
        2
    );

    let big = vec![b'a'; plait_protocol::host::REQUEST_LIMIT];
    let mut too_big_stdin = parse(&["send", "t1", "-"], None).unwrap().command;
    assert_eq!(
        preflight(&mut too_big_stdin, Cursor::new(&big))
            .unwrap_err()
            .code,
        2
    );

    let huge = vec![b'a'; plait_protocol::host::REQUEST_LIMIT + 1];
    let mut huge_stdin = parse(&["send", "t1", "-"], None).unwrap().command;
    assert_eq!(
        preflight(&mut huge_stdin, Cursor::new(&huge))
            .unwrap_err()
            .code,
        2
    );

    let big_text = "a".repeat(plait_protocol::host::REQUEST_LIMIT);
    let mut too_big_arg = parse(&["send", "t1", &big_text], None).unwrap().command;
    assert_eq!(
        preflight(&mut too_big_arg, Cursor::new(b""))
            .unwrap_err()
            .code,
        2
    );

    // Even if execute is called directly without preflight, oversized sends never touch the wire.
    let (result, output) = scripted(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text(big_text),
            queue: false,
            request_id: None,
        },
        vec![(json!({"op":"host_info"}), info(7))],
    );
    assert_eq!(result.unwrap_err().code, 2);
    assert!(output.is_empty());
}

fn info(version: u32) -> String {
    json!({"ok":true,"result":{"schema":1,"release":"preview","build_id":null,"protocol_min":1,"protocol_max":version,"capabilities":["thread_pins_v1","thread_agents_v1"],"storage_schema":1}}).to_string() + "\n"
}

fn rejected(code: &str) -> String {
    format!(" {{ \"ok\" : false, \"error\": {{\"code\":\"{code}\",\"message\":\"detail\"}} }}\n")
}

fn status(version: u32) -> String {
    format!(
        " {{\"ok\":true, \"result\":{{\"protocol_version\":{version},\"default_model\":null,\"models\":[]}}}}\n"
    )
}

fn status_with_default(version: u32, provider: &str, model_id: &str) -> String {
    json!({
        "ok": true,
        "result": {
            "protocol_version": version,
            "default_model": {"provider": provider, "model_id": model_id},
            "models": [{"provider": provider, "model_id": model_id, "name": "Default", "authenticated": true}]
        }
    })
    .to_string()
        + "\n"
}

fn thread_reply_with_status(
    id: &str,
    provider: &str,
    model_id: &str,
    harness: Option<&str>,
    status: &str,
) -> String {
    let mut thread = json!({
        "id": id,
        "checkout": "/repo",
        "model": {"provider": provider, "model_id": model_id},
        "status": status,
        "messages": [],
        "live_text": "",
        "tools": [],
        "pending_approval": null,
        "error": null,
        "truncated": false
    });
    if let Some(harness) = harness {
        thread["harness"] =
            json!({"id": harness, "version": null, "mode": "ask", "reported": null});
    }
    json!({"ok": true, "result": {"thread": thread}}).to_string() + "\n"
}

fn thread_reply(id: &str, provider: &str, model_id: &str, harness: Option<&str>) -> String {
    thread_reply_with_status(id, provider, model_id, harness, "idle")
}

fn harnesses_reply(codex_models: Value, claude_models: Value) -> String {
    json!({
        "ok": true,
        "result": {
            "harnesses": [
                {
                    "id": "pi",
                    "name": "Pi",
                    "state": "ready",
                    "note": null,
                    "version": null,
                    "supported": null,
                    "path": null,
                    "capabilities": {"steer": true, "approvals": true, "thinking": true, "usage": true},
                    "protection": "Plait",
                    "models": null
                },
                {
                    "id": "codex",
                    "name": "Codex",
                    "state": "ready",
                    "note": null,
                    "version": "0.169.0",
                    "supported": {"min": "0.169.0", "tested": "0.169.0"},
                    "path": "/bin/codex",
                    "capabilities": {"steer": true, "approvals": true, "thinking": true, "usage": true},
                    "protection": "Codex",
                    "models": codex_models,
                    "modes": [{"id": "ask", "label": "Ask", "detail": "Asks."}],
                    "default_mode": "ask"
                },
                {
                    "id": "claude",
                    "name": "Claude Code",
                    "state": "ready",
                    "note": null,
                    "version": "2.1.326",
                    "supported": {"min": "2.1.290", "tested": "2.1.326"},
                    "path": "/bin/claude",
                    "capabilities": {"steer": true, "approvals": true, "thinking": true, "usage": true},
                    "protection": "Claude",
                    "models": claude_models,
                    "modes": [{"id": "ask", "label": "Ask", "detail": "Asks."}],
                    "default_mode": "ask"
                }
            ]
        }
    })
    .to_string()
        + "\n"
}

struct Script(RefCell<VecDeque<(Value, Result<String, Error>)>>);

impl Wire for Script {
    fn lines(
        &self,
        request: &impl serde::Serialize,
    ) -> Result<impl FnMut() -> Result<Vec<u8>, Error>, Error> {
        let (expected, reply) = self.0.borrow_mut().pop_front().expect("unexpected request");
        assert_eq!(serde_json::to_value(request).unwrap(), expected);
        let reply = reply?;
        let mut lines = reply
            .split_inclusive('\n')
            .map(|line| line.as_bytes().to_vec())
            .collect::<VecDeque<_>>();
        Ok(move || {
            lines
                .pop_front()
                .ok_or_else(|| Error::Transport("End of scripted stream".into()))
        })
    }
}

const TEST_SOCKET: &str = "/run/plait/host.sock";

fn scripted(command: Command, script: Vec<(Value, String)>) -> (Result<(), Failure>, Vec<u8>) {
    scripted_output(command, script, true)
}

fn scripted_output(
    command: Command,
    script: Vec<(Value, String)>,
    json: bool,
) -> (Result<(), Failure>, Vec<u8>) {
    scripted_results(
        command,
        script
            .into_iter()
            .map(|(req, reply)| (req, Ok(reply)))
            .collect(),
        Path::new(TEST_SOCKET),
        json,
    )
}

fn with_version(mut value: Value, version: u32) -> Value {
    if version > 1 {
        value["protocol_version"] = json!(version);
    }
    value
}

fn scripted_results(
    command: Command,
    script: Vec<(Value, Result<String, Error>)>,
    socket: &Path,
    json: bool,
) -> (Result<(), Failure>, Vec<u8>) {
    scripted_with_id(command, script, socket, None, json)
}

fn scripted_with_id(
    command: Command,
    script: Vec<(Value, Result<String, Error>)>,
    socket: &Path,
    generated_id: Option<&str>,
    json: bool,
) -> (Result<(), Failure>, Vec<u8>) {
    let client = Script(RefCell::new(script.into()));
    let mut out = Output {
        writer: Vec::new(),
        json,
    };
    let result = execute(&client, command, socket, generated_id, &mut out);
    assert!(client.0.borrow().is_empty(), "missing request");
    (result, out.writer)
}

fn current(command: Command, request: Value, reply: &str) -> (Result<(), Failure>, Vec<u8>) {
    scripted(
        command,
        vec![
            (json!({"op":"host_info"}), info(7)),
            (request, reply.to_owned()),
        ],
    )
}

#[test]
fn read_commands_send_desktop_requests_and_preserve_wire_lines() {
    let cases = [
        (
            Command::Threads {
                all: false,
                checkout: Some("/repo".into()),
            },
            json!({"op":"list_threads","checkout":"/repo","protocol_version":3,"include_agents":true,"include_pins":true}),
            " {\"ok\":true,\"result\":{\"threads\":[],\"next_cursor\":null}}\n",
        ),
        (
            Command::Threads {
                all: true,
                checkout: None,
            },
            json!({"op":"list_threads","protocol_version":3,"include_agents":true,"include_pins":true}),
            "{\"ok\":true,\"result\":{\"threads\":[],\"next_cursor\":null}}\n",
        ),
        (
            Command::Automations,
            json!({"op":"list_automations"}),
            "{ \"ok\":true,\"result\":{\"automations\":[]}}\n",
        ),
    ];
    for (command, request, reply) in cases {
        let (result, output) = current(command, request, reply);
        result.unwrap();
        assert_eq!(output, reply.as_bytes());
    }
    let missing = rejected("not_found");
    let (result, _) = current(
        Command::Automation("a".into()),
        json!({"op":"get_automation","id":"a"}),
        &missing,
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 3);
    assert_eq!(failure.line.unwrap(), missing.as_bytes());
}

#[test]
fn write_commands_match_desktop_requests_and_resolve_default_models() {
    // 1. Pi new with default model resolved from status.
    let pi_model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let expected_pi = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &pi_model,
            "req-pi".into(),
            Some(ThinkingLevel::Medium),
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let reply = thread_reply("t-pi", "faux", "faux-1", None);
    let (result, output) = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: None,
            mode: None,
            thinking: Some(ThinkingLevel::Medium),
            request_id: Some("req-pi".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"status","protocol_version":7}),
                status_with_default(7, "faux", "faux-1"),
            ),
            (expected_pi, reply.clone()),
        ],
    );
    result.unwrap();
    assert_eq!(output, reply.as_bytes());

    // 2. Codex new resolves the first model in the harnesses catalog and sends mode/thinking.
    let codex_model = ModelChoice {
        provider: "codex".into(),
        model_id: "gpt-first".into(),
    };
    let expected_codex = with_version(
        serde_json::to_value(
            Request::create_thread(
                "/repo".into(),
                &codex_model,
                "req-codex".into(),
                Some(ThinkingLevel::High),
                HarnessId::Codex,
                7,
            )
            .with_mode(Some("ask".into())),
        )
        .unwrap(),
        7,
    );
    let harnesses = harnesses_reply(
        json!([
            {"provider":"codex","model_id":"gpt-first","name":"First","authenticated":true},
            {"provider":"codex","model_id":"gpt-second","name":"Second","authenticated":true}
        ]),
        json!([
            {"provider":"claude","model_id":"sonnet-first","name":"Sonnet","authenticated":true}
        ]),
    );
    let reply = thread_reply("t-codex", "codex", "gpt-first", Some("codex"));
    let (result, output) = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: Some(HarnessId::Codex),
            model: None,
            mode: Some("ask".into()),
            thinking: Some(ThinkingLevel::High),
            request_id: Some("req-codex".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"harnesses","protocol_version":7}),
                harnesses.clone(),
            ),
            (expected_codex, reply.clone()),
        ],
    );
    result.unwrap();
    assert_eq!(output, reply.as_bytes());

    // 3. Claude Code new resolves the first model in the harnesses catalog.
    let claude_model = ModelChoice {
        provider: "claude".into(),
        model_id: "sonnet-first".into(),
    };
    let expected_claude = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &claude_model,
            "req-claude".into(),
            None,
            HarnessId::Claude,
            7,
        ))
        .unwrap(),
        7,
    );
    let reply = thread_reply("t-claude", "claude", "sonnet-first", Some("claude"));
    let (result, output) = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: Some(HarnessId::Claude),
            model: None,
            mode: None,
            thinking: None,
            request_id: Some("req-claude".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (json!({"op":"harnesses","protocol_version":7}), harnesses),
            (expected_claude, reply.clone()),
        ],
    );
    result.unwrap();
    assert_eq!(output, reply.as_bytes());

    // 4. send at protocol 1 omits approval; at protocol 2+ sends approval "ask"; --queue sends follow_up.
    let submit_reply =
        "{\"ok\":true,\"result\":{\"thread_id\":\"t1\",\"request_id\":\"r1\",\"accepted\":true}}\n";
    let expected_v1 =
        serde_json::to_value(Request::submit("t1".into(), "r1".into(), "hi".into(), None)).unwrap();
    assert!(expected_v1.get("approval").is_none());
    let (result, output) = scripted(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(1)),
            (expected_v1, submit_reply.into()),
        ],
    );
    result.unwrap();
    assert_eq!(output, submit_reply.as_bytes());

    let expected_v7 = with_version(
        serde_json::to_value(Request::submit(
            "t1".into(),
            "r1".into(),
            "hi".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        7,
    );
    let (result, output) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        expected_v7,
        submit_reply,
    );
    result.unwrap();
    assert_eq!(output, submit_reply.as_bytes());

    let expected_queue = with_version(
        serde_json::to_value(Request::submit_when_busy(
            "t1".into(),
            "r1".into(),
            "hi".into(),
            ApprovalMode::Ask,
            QueueMode::FollowUp,
        ))
        .unwrap(),
        7,
    );
    let (result, output) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::StdinText("hi".into()),
            queue: true,
            request_id: Some("r1".into()),
        },
        expected_queue,
        submit_reply,
    );
    result.unwrap();
    assert_eq!(output, submit_reply.as_bytes());

    // 5. stop uses the negotiated protocol version.
    let stop_reply = thread_reply_with_status("t1", "faux", "faux-1", None, "stopped");
    let expected_stop = serde_json::to_value(Request::stop("t1".into(), 7)).unwrap();
    let (result, output) = current(Command::Stop("t1".into()), expected_stop, &stop_reply);
    result.unwrap();
    assert_eq!(output, stop_reply.as_bytes());

    // 6. automation run matches desktop automations::Request::RunAutomationNow.
    let run_reply = "{\"ok\":true,\"result\":{\"occurrence\":{\"automation_id\":\"a1\",\"request_id\":\"manual-1\",\"due\":10,\"outcome\":\"pending\"}}}\n";
    let expected_run = serde_json::to_value(automations::Request::RunAutomationNow {
        id: "a1".into(),
        request_id: "click-1".into(),
    })
    .unwrap();
    let (result, output) = current(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: Some("click-1".into()),
        },
        expected_run,
        run_reply,
    );
    result.unwrap();
    assert_eq!(output, run_reply.as_bytes());
}

#[test]
fn write_human_output_formats_concisely_without_claiming_a_run_mode() {
    let submit_reply =
        "{\"ok\":true,\"result\":{\"thread_id\":\"t1\",\"request_id\":\"r1\",\"accepted\":true}}\n";
    let (result, bytes) = scripted_output(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                with_version(
                    serde_json::to_value(Request::submit(
                        "t1".into(),
                        "r1".into(),
                        "hi".into(),
                        Some(ApprovalMode::Ask),
                    ))
                    .unwrap(),
                    7,
                ),
                submit_reply.into(),
            ),
        ],
        false,
    );
    result.unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("t1") && text.contains("r1"));
    assert!(!text.to_lowercase().contains("ask") && !text.to_lowercase().contains("auto"));
}

#[test]
fn new_without_default_or_models_exits_8_and_pi_with_mode_exits_2() {
    let failure = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: None,
            mode: None,
            thinking: None,
            request_id: None,
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (json!({"op":"status","protocol_version":7}), status(7)),
        ],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 8);

    let failure = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: Some(HarnessId::Codex),
            model: None,
            mode: None,
            thinking: None,
            request_id: None,
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"harnesses","protocol_version":7}),
                harnesses_reply(json!([]), json!([])),
            ),
        ],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 8);

    let failure = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: Some(HarnessId::Pi),
            model: Some(ModelChoice {
                provider: "faux".into(),
                model_id: "faux-1".into(),
            }),
            mode: Some("ask".into()),
            thinking: None,
            request_id: None,
        },
        vec![(json!({"op":"host_info"}), info(7))],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 2);
}

#[test]
fn write_version_minimums_and_automation_run_probe_refuse_old_hosts() {
    // A command, the replies the fake host gives, and what the command prints.
    type Case<'a> = (Command, Vec<(Value, String)>, &'a str);
    let cases: Vec<Case> = vec![
        (
            Command::Send {
                thread: "t1".into(),
                message: Message::Text("hi".into()),
                queue: true,
                request_id: None,
            },
            vec![(json!({"op":"host_info"}), info(2))],
            "protocol 3",
        ),
        (
            Command::New {
                checkout: Some("/repo".into()),
                harness: None,
                model: Some(ModelChoice {
                    provider: "p".into(),
                    model_id: "m".into(),
                }),
                mode: None,
                thinking: Some(ThinkingLevel::Low),
                request_id: None,
            },
            legacy(2),
            "protocol 3",
        ),
        (
            Command::New {
                checkout: Some("/repo".into()),
                harness: Some(HarnessId::Codex),
                model: Some(ModelChoice {
                    provider: "codex".into(),
                    model_id: "m".into(),
                }),
                mode: None,
                thinking: None,
                request_id: None,
            },
            vec![(json!({"op":"host_info"}), info(3))],
            "protocol 4",
        ),
        (
            Command::New {
                checkout: Some("/repo".into()),
                harness: None,
                model: Some(ModelChoice {
                    provider: "p".into(),
                    model_id: "m".into(),
                }),
                mode: Some("ask".into()),
                thinking: None,
                request_id: None,
            },
            vec![(json!({"op":"host_info"}), info(3))],
            "protocol 4",
        ),
    ];
    for (command, script, expected) in cases {
        let failure = scripted(command, script).0.unwrap_err();
        assert_eq!(failure.code, 5);
        assert!(failure.message.contains(expected), "{}", failure.message);
    }

    // automation run on a host without automations probes list_automations and exits 5.
    let failure = scripted_with_id(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: None,
        },
        vec![
            (json!({"op":"host_info"}), Ok(info(1))),
            (
                json!({"op":"run_automation_now","id":"a1","request_id":"c1"}),
                Ok(rejected("invalid_request")),
            ),
            (
                json!({"op":"list_automations"}),
                Ok(rejected("invalid_request")),
            ),
        ],
        Path::new(TEST_SOCKET),
        Some("c1"),
        true,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 5);
    assert_eq!(
        failure.line.unwrap(),
        rejected("invalid_request").as_bytes()
    );

    // automation run on a host WITH automations keeps exit 2 on invalid_request.
    let failure = scripted_with_id(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: None,
        },
        vec![
            (json!({"op":"host_info"}), Ok(info(7))),
            (
                json!({"op":"run_automation_now","id":"a1","request_id":"c1"}),
                Ok(rejected("invalid_request")),
            ),
            (
                json!({"op":"list_automations"}),
                Ok("{\"ok\":true,\"result\":{\"automations\":[]}}\n".into()),
            ),
        ],
        Path::new(TEST_SOCKET),
        Some("c1"),
        true,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 2);

    // A repeat with --click-id still lets the probe find an old host (exit 5);
    // on a host with automations, its rejection leaves the outcome unknown (7).
    for (automations, code) in [
        (rejected("invalid_request"), 5),
        (
            "{\"ok\":true,\"result\":{\"automations\":[]}}\n".to_owned(),
            7,
        ),
    ] {
        let failure = scripted_with_id(
            Command::AutomationRun {
                id: "a1".into(),
                click_id: Some("c1".into()),
            },
            vec![
                (json!({"op":"host_info"}), Ok(info(7))),
                (
                    json!({"op":"run_automation_now","id":"a1","request_id":"c1"}),
                    Ok(rejected("invalid_request")),
                ),
                (json!({"op":"list_automations"}), Ok(automations)),
            ],
            Path::new(TEST_SOCKET),
            None,
            true,
        )
        .0
        .unwrap_err();
        assert_eq!(failure.code, code, "{}", failure.message);
        if code == 7 {
            assert!(
                failure.message.contains("--click-id c1"),
                "{}",
                failure.message
            );
        }
    }
}

#[test]
fn write_error_mapping_treats_internal_unknown_and_lost_replies_as_exit_7() {
    let submit_req = with_version(
        serde_json::to_value(Request::submit(
            "t1".into(),
            "r1".into(),
            "hello world".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        7,
    );
    for (code, exit) in [
        ("invalid_request", 2),
        ("not_found", 3),
        ("checkout_missing", 3),
        ("busy", 4),
        ("conflict", 4),
        ("resource_exhausted", 4),
        ("permission_denied", 6),
        ("model_unavailable", 8),
        ("internal", 7),
        ("future_error", 7),
    ] {
        let line = rejected(code);
        let failure = scripted_with_id(
            Command::Send {
                thread: "t1".into(),
                message: Message::Text("hello world".into()),
                queue: false,
                request_id: None,
            },
            vec![
                (json!({"op":"host_info"}), Ok(info(7))),
                (submit_req.clone(), Ok(line.clone())),
            ],
            Path::new(TEST_SOCKET),
            Some("r1"),
            true,
        )
        .0
        .unwrap_err();
        assert_eq!(failure.code, exit, "{code}");
        assert_eq!(failure.line.unwrap(), line.as_bytes(), "{code}");
        if exit == 7 {
            assert!(failure.message.contains("r1"), "{}", failure.message);
            assert!(
                failure.message.contains(
                    "plait --socket /run/plait/host.sock send t1 --request-id r1 --json 'hello world'"
                ),
                "{}",
                failure.message
            );
        }
    }

    // Connection failure BEFORE sending exits 5, never 7.
    let (result, output) = scripted_with_id(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: None,
        },
        vec![
            (json!({"op":"host_info"}), Ok(info(7))),
            (
                with_version(
                    serde_json::to_value(Request::submit(
                        "t1".into(),
                        "r1".into(),
                        "hi".into(),
                        Some(ApprovalMode::Ask),
                    ))
                    .unwrap(),
                    7,
                ),
                Err(Error::Transport("cannot connect".into())),
            ),
        ],
        Path::new(TEST_SOCKET),
        Some("r1"),
        true,
    );
    assert_eq!(result.unwrap_err().code, 5);
    assert!(output.is_empty());
}

#[test]
fn lost_or_invalid_replies_after_sending_exit_7_with_exact_recovery_lines() {
    // 1. new with resolved default model: lost reply includes chosen --model and --request-id.
    let (result, output) = scripted_results(
        Command::New {
            checkout: Some("/my repo".into()),
            harness: None,
            model: None,
            mode: None,
            thinking: Some(ThinkingLevel::Low),
            request_id: Some("req-lost".into()),
        },
        vec![
            (json!({"op":"host_info"}), Ok(info(7))),
            (
                json!({"op":"status","protocol_version":7}),
                Ok(status_with_default(7, "faux", "faux-1")),
            ),
            (
                with_version(
                    serde_json::to_value(Request::create_thread(
                        "/my repo".into(),
                        &ModelChoice {
                            provider: "faux".into(),
                            model_id: "faux-1".into(),
                        },
                        "req-lost".into(),
                        Some(ThinkingLevel::Low),
                        HarnessId::Pi,
                        7,
                    ))
                    .unwrap(),
                    7,
                ),
                Ok(String::new()),
            ),
        ],
        Path::new("/run/plait/host.sock"),
        true,
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(failure.line.is_none());
    assert!(output.is_empty());
    assert!(failure.message.contains("Request ID: req-lost"));
    assert!(
        failure.message.contains(
            "plait --socket /run/plait/host.sock new --checkout '/my repo' --model faux/faux-1 --thinking low --request-id req-lost --json"
        ),
        "{}",
        failure.message
    );

    // 2. send with stdin and --queue: malformed reply exits 7 with `-` repeat line.
    let (result, output) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::StdinText("secret-stdin-body".into()),
            queue: true,
            request_id: Some("req-send".into()),
        },
        with_version(
            serde_json::to_value(Request::submit_when_busy(
                "t1".into(),
                "req-send".into(),
                "secret-stdin-body".into(),
                ApprovalMode::Ask,
                QueueMode::FollowUp,
            ))
            .unwrap(),
            7,
        ),
        "not json\n",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(failure.line.is_none());
    assert!(output.is_empty());
    assert!(failure.message.contains("Request ID: req-send"));
    assert!(
        failure.message.contains(
            "plait --socket /run/plait/host.sock send t1 --queue --request-id req-send --json -"
        ),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("Pipe the same message again."),
        "{}",
        failure.message
    );
    assert!(
        !failure.message.contains("secret-stdin-body"),
        "{}",
        failure.message
    );

    // 3. send with unconfirmed acceptance (accepted: false) exits 7.
    let (result, output) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("-dash".into()),
            queue: false,
            request_id: Some("req-dash".into()),
        },
        with_version(
            serde_json::to_value(Request::submit(
                "t1".into(),
                "req-dash".into(),
                "-dash".into(),
                Some(ApprovalMode::Ask),
            ))
            .unwrap(),
            7,
        ),
        "{\"ok\":true,\"result\":{\"thread_id\":\"t1\",\"request_id\":\"req-dash\",\"accepted\":false}}\n",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(output.is_empty());
    assert!(
        failure.message.contains(
            "plait --socket /run/plait/host.sock send t1 --request-id req-dash --json -- -dash"
        ),
        "{}",
        failure.message
    );

    // 4. automation run: lost reply exits 7 with click ID and repeat command.
    let (result, output) = current(
        Command::AutomationRun {
            id: "auto-1".into(),
            click_id: Some("click-7".into()),
        },
        json!({"op":"run_automation_now","id":"auto-1","request_id":"click-7"}),
        "",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(output.is_empty());
    assert!(failure.message.contains("Click ID: click-7"));
    assert!(
        failure.message.contains(
            "plait --socket /run/plait/host.sock automation run auto-1 --click-id click-7 --json"
        ),
        "{}",
        failure.message
    );

    // 5. stop: lost reply exits 7 and suggests `plait show THREAD` without repeating stop.
    let (result, output) = current(
        Command::Stop("t-stop".into()),
        json!({"op":"stop","thread_id":"t-stop","protocol_version":7}),
        "",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(output.is_empty());
    assert!(failure.message.contains("t-stop"));
    assert!(
        failure
            .message
            .contains("plait --socket /run/plait/host.sock show t-stop --json"),
        "{}",
        failure.message
    );
}

#[test]
fn repeated_new_or_automation_run_keeps_exit_7_when_target_disappeared() {
    let create_req = with_version(
        serde_json::to_value(Request::create_thread(
            "/gone".into(),
            &ModelChoice {
                provider: "faux".into(),
                model_id: "faux-1".into(),
            },
            "req-repeat".into(),
            None,
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let missing_checkout = rejected("checkout_missing");
    let failure = current(
        Command::New {
            checkout: Some("/gone".into()),
            harness: None,
            model: Some(ModelChoice {
                provider: "faux".into(),
                model_id: "faux-1".into(),
            }),
            mode: None,
            thinking: None,
            request_id: Some("req-repeat".into()),
        },
        create_req,
        &missing_checkout,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure.message.contains("still unknown"),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), missing_checkout.as_bytes());

    let missing_auto = rejected("not_found");
    let failure = current(
        Command::AutomationRun {
            id: "deleted".into(),
            click_id: Some("click-repeat".into()),
        },
        json!({"op":"run_automation_now","id":"deleted","request_id":"click-repeat"}),
        &missing_auto,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure.message.contains("still unknown"),
        "{}",
        failure.message
    );
    assert!(failure.message.contains("click-repeat"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock automation run deleted --click-id click-repeat --json"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), missing_auto.as_bytes());
}

#[test]
fn show_stops_after_first_reply_and_watch_emits_each_snapshot() {
    let snapshot = json!({"id":"t","checkout":"/repo","model":{"provider":"p","model_id":"m"},"status":"idle","messages":[],"live_text":"","tools":[],"pending_approval":null,"error":null,"truncated":false});
    let first = format!(" {{\"ok\":true,\"result\":{{\"thread\":{snapshot}}}}}\n");
    let event = format!(" {{\"event\":\"snapshot\", \"thread\":{snapshot}}}\n");
    let request = json!({"op":"watch","thread_id":"t","protocol_version":7,"include_agents":true,"include_pins":true});
    let wire = first.clone() + &event + &rejected("not_found");
    let (result, output) = current(Command::Show("t".into()), request.clone(), &wire);
    result.unwrap();
    assert_eq!(output, first.as_bytes());
    let (result, output) = current(Command::Watch("t".into()), request, &wire);
    assert_eq!(result.unwrap_err().code, 3);
    assert_eq!(output, (first + &event).as_bytes());
}

fn legacy(version: u32) -> Vec<(Value, String)> {
    let mut script = vec![(json!({"op":"host_info"}), rejected("invalid_request"))];
    for v in (version..=PROTOCOL_VERSION).rev() {
        let request = if v > 1 {
            json!({"op":"status","protocol_version":v})
        } else {
            json!({"op":"status"})
        };
        script.push((
            request,
            if v == version {
                status(v)
            } else {
                rejected("invalid_request")
            },
        ));
    }
    script
}

#[test]
fn legacy_negotiation_reuses_status_and_omits_v1_fields() {
    for version in [1, 4] {
        let (result, output) = scripted(Command::Status, legacy(version));
        result.unwrap();
        assert_eq!(output, status(version).as_bytes());
    }
    let mut script = legacy(1);
    script.push((
        json!({"op":"list_threads","checkout":"/repo"}),
        "{\"ok\":true,\"result\":{\"threads\":[]}}\n".into(),
    ));
    scripted(
        Command::Threads {
            checkout: Some("/repo".into()),
            all: false,
        },
        script,
    )
    .0
    .unwrap();

    // Legacy new reuses the negotiated status reply without calling status twice.
    let mut script = legacy(1);
    script.last_mut().unwrap().1 = status_with_default(1, "faux", "faux-1");
    script.push((
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &ModelChoice {
                provider: "faux".into(),
                model_id: "faux-1".into(),
            },
            "req-v1".into(),
            None,
            HarnessId::Pi,
            1,
        ))
        .unwrap(),
        thread_reply("t-v1", "faux", "faux-1", None),
    ));
    scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: None,
            mode: None,
            thinking: None,
            request_id: Some("req-v1".into()),
        },
        script,
    )
    .0
    .unwrap();
}

#[test]
fn version_minimum_and_automation_probe_refuse_unsupported_hosts() {
    let all = || Command::Threads {
        checkout: None,
        all: true,
    };
    for script in [legacy(2), vec![(json!({"op":"host_info"}), info(2))]] {
        let failure = scripted(all(), script).0.unwrap_err();
        assert_eq!(failure.code, 5);
        assert!(failure.message.contains("protocol 3"));
    }
    for command in [Command::Automations, Command::Automation("id".into())] {
        let mut script = vec![(json!({"op":"host_info"}), info(1))];
        if matches!(command, Command::Automation(_)) {
            script.push((
                json!({"op":"get_automation","id":"id"}),
                rejected("invalid_request"),
            ));
        }
        script.push((
            json!({"op":"list_automations"}),
            rejected("invalid_request"),
        ));
        let failure = scripted(command, script).0.unwrap_err();
        assert_eq!(failure.code, 5);
        assert_eq!(
            failure.line.unwrap(),
            rejected("invalid_request").as_bytes()
        );
    }
}

#[test]
fn rejected_reads_preserve_errors_and_map_exit_codes() {
    for (code, exit) in [
        ("internal", 1),
        ("invalid_request", 2),
        ("not_found", 3),
        ("checkout_missing", 3),
        ("busy", 4),
        ("conflict", 4),
        ("resource_exhausted", 4),
        ("permission_denied", 6),
        ("model_unavailable", 8),
        ("future_error", 1),
    ] {
        let line = rejected(code);
        let failure = current(
            Command::Status,
            json!({"op":"status","protocol_version":7}),
            &line,
        )
        .0
        .unwrap_err();
        assert_eq!(failure.code, exit);
        assert_eq!(failure.line.unwrap(), line.as_bytes());
    }
}

#[test]
fn versions_use_the_overlap_and_leave_versionless_reads_available() {
    let host = |min, max| {
        let mut reply: Value = serde_json::from_str(&info(max)).unwrap();
        reply["result"]["protocol_min"] = json!(min);
        (json!({"op":"host_info"}), reply.to_string() + "\n")
    };
    let (result, _) = scripted(Command::Status, vec![host(8, 9)]);
    assert_eq!(result.unwrap_err().code, 5);
    // A newer minimum still permits versionless automation operations.
    scripted(
        Command::Automations,
        vec![
            host(8, 9),
            (
                json!({"op":"list_automations"}),
                "{\"ok\":true,\"result\":{\"automations\":[]}}\n".into(),
            ),
        ],
    )
    .0
    .unwrap();
    scripted(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: Some("c1".into()),
        },
        vec![
            host(8, 9),
            (
                json!({"op":"run_automation_now","id":"a1","request_id":"c1"}),
                "{\"ok\":true,\"result\":{\"occurrence\":{\"request_id\":\"manual-1\",\"due\":1,\"outcome\":\"pending\"}}}\n".into(),
            ),
        ],
    )
    .0
    .unwrap();
    scripted(Command::Threads { checkout: None, all: true }, vec![
        host(4, 9),
        (json!({"op":"list_threads","protocol_version":4,"include_agents":true,"include_pins":true}),
         "{\"ok\":true,\"result\":{\"threads\":[],\"next_cursor\":null}}\n".into()),
    ]).0.unwrap();
}

#[test]
fn malformed_frames_and_wrong_thread_are_rejected_before_json_output() {
    let request = json!({"op":"watch","thread_id":"t","protocol_version":7,"include_agents":true,"include_pins":true});
    for reply in [
        "broken\n",
        "{\"ok\":true,\"result\":{\"thread\":{\"id\":\"other\",\"checkout\":\"/repo\",\"model\":{\"provider\":\"p\",\"model_id\":\"m\"},\"status\":\"idle\",\"messages\":[],\"live_text\":\"\",\"tools\":[],\"truncated\":false}}}\n",
    ] {
        let (result, output) = current(Command::Show("t".into()), request.clone(), reply);
        assert_eq!(result.unwrap_err().code, 1);
        assert!(output.is_empty());
    }
}

#[test]
fn status_combines_host_info_and_the_negotiated_status_in_one_object() {
    let model = json!({"provider":"p","model_id":"m"});
    let models = json!([{"provider":"p","model_id":"m","name":"Fast","authenticated":true}]);
    let fields = json!({"protocol_version":7, "default_model":model, "models":models});
    let reply = json!({"ok":true,"result":fields}).to_string() + "\n";
    let (result, output) = scripted(
        Command::Status,
        vec![
            (json!({"op":"host_info"}), info(9)),
            (json!({"op":"status","protocol_version":7}), reply),
        ],
    );
    result.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&output).unwrap(),
        json!({
            "ok":true,"result":{"release":"preview","protocol_min":1,"protocol_max":9,
            "protocol_version":7,"default_model":model,"models":models}
        })
    );
    assert!(output.ends_with(b"\n"));
}

fn summary(id: usize) -> Value {
    json!({"id":format!("t{id}"), "checkout":"/repo","model":{"provider":"p","model_id":"m"},"status":"idle"})
}

fn page(rows: Vec<Value>, next: Option<&str>) -> String {
    json!({"ok":true, "result":{"threads":rows,"next_cursor":next}}).to_string() + "\n"
}

fn list_request(cursor: Option<&str>) -> Value {
    let mut request = json!({"op":"list_threads","protocol_version":3,"checkout":"/repo","include_pins":true,"include_agents":true});
    if let Some(cursor) = cursor {
        request["cursor"] = json!(cursor);
    }
    request
}

fn checkout_threads() -> Command {
    Command::Threads {
        checkout: Some("/repo".into()),
        all: false,
    }
}

#[test]
fn lists_101_threads_and_merges_an_updated_id_in_human_output() {
    let first = page((0..100).map(summary).collect(), Some("second"));
    let mut updated = summary(0);
    updated["title"] = json!("Updated");
    let second = page(vec![updated, summary(100)], None);
    let checkout = || Command::Threads {
        checkout: Some("/current".into()),
        all: false,
    };
    let mut initial = list_request(None);
    initial["checkout"] = json!("/current");
    let script = vec![
        (json!({"op":"host_info"}), info(7)),
        (initial, first.clone()),
        (list_request(Some("second")), second.clone()),
    ];
    let (result, bytes) = scripted(checkout(), script.clone());
    result.unwrap();
    assert_eq!(bytes, (first + &second).as_bytes());
    let (result, bytes) = scripted_output(checkout(), script, false);
    result.unwrap();
    let output = String::from_utf8(bytes).unwrap();
    assert_eq!(output.lines().count(), 101);
    assert!(output.lines().any(|line| line.starts_with("t100  ")));
    assert!(
        output
            .lines()
            .any(|line| line.starts_with("t0  ") && line.ends_with("Updated"))
    );
}

#[test]
fn scoped_listings_reject_a_different_checkout_on_any_page() {
    let mut other = summary(2);
    other["checkout"] = json!("/other");
    let mixed = page(vec![summary(1), other.clone()], None);
    let mut old_host = legacy(1);
    old_host.push((
        json!({"op":"list_threads","checkout":"/repo"}),
        mixed.clone(),
    ));
    let first = page(vec![summary(0)], Some("next"));
    for (script, expected_output) in [
        (old_host, ""),
        (
            vec![
                (json!({"op":"host_info"}), info(3)),
                (list_request(None), mixed),
            ],
            "",
        ),
        (
            vec![
                (json!({"op":"host_info"}), info(3)),
                (list_request(None), first.clone()),
                (list_request(Some("next")), page(vec![other], None)),
            ],
            first.as_str(),
        ),
    ] {
        let (result, output) = scripted(checkout_threads(), script);
        let failure = result.unwrap_err();
        assert_eq!(failure.code, 1);
        assert!(failure.message.contains("different checkout"));
        assert_eq!(output, expected_output.as_bytes());
    }
}

#[test]
fn all_threads_can_page_across_checkouts() {
    let mut other = summary(1);
    other["checkout"] = json!("/other");
    let first = page(vec![summary(0), other], Some("next"));
    let second = page(vec![], None);
    let request =
        json!({"op":"list_threads","protocol_version":3,"include_pins":true,"include_agents":true});
    let mut next = request.clone();
    next["cursor"] = json!("next");
    let (result, bytes) = scripted(
        Command::Threads {
            checkout: None,
            all: true,
        },
        vec![
            (json!({"op":"host_info"}), info(3)),
            (request, first.clone()),
            (next, second.clone()),
        ],
    );
    result.unwrap();
    assert_eq!(bytes, (first + &second).as_bytes());
}

#[test]
fn only_legacy_listings_may_omit_next_cursor() {
    let rows: Vec<_> = (0..100).map(summary).collect();
    let reply = json!({"ok":true, "result":{"threads":rows}}).to_string() + "\n";
    let (result, output) = scripted(
        checkout_threads(),
        vec![
            (json!({"op":"host_info"}), info(3)),
            (list_request(None), reply.clone()),
        ],
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 1);
    assert!(failure.message.contains("next_cursor"));
    assert!(output.is_empty());

    let mut script = legacy(2);
    script.push((
        json!({"op":"list_threads","checkout":"/repo"}),
        reply.clone(),
    ));
    let (result, output) = scripted(checkout_threads(), script);
    result.unwrap();
    assert_eq!(output, reply.as_bytes());
}

#[test]
fn pagination_rejects_oversized_pages_repeated_cursors_and_empty_continuations() {
    for (first, more) in [
        (page((0..101).map(summary).collect(), None), None),
        (page(vec![], Some("next")), None),
        (
            page(vec![summary(0)], Some("next")),
            Some(page(vec![summary(1)], Some("next"))),
        ),
    ] {
        let mut script = vec![
            (json!({"op":"host_info"}), info(7)),
            (list_request(None), first),
        ];
        if let Some(more) = more {
            script.push((list_request(Some("next")), more));
        }
        let (result, bytes) = scripted_output(checkout_threads(), script, false);
        assert_eq!(result.unwrap_err().code, 1);
        assert!(bytes.is_empty());
    }
}

#[test]
fn pagination_accepts_the_total_limit_only_on_the_last_page() {
    let mut cursor = std::collections::HashSet::new();
    let mut request = threads_request(Some("/repo".into()), 3, 1);
    for (next, expected_ok) in [(None, true), (Some("more"), false)] {
        let last: ThreadsPage = serde_json::from_value(json!({
            "threads":[summary(0)],"next_cursor":next
        }))
        .unwrap();
        let mut count = 9_999;
        assert_eq!(
            advance_thread_page(&mut request, &last, &mut cursor, &mut count).is_ok(),
            expected_ok
        );
    }
}

#[test]
fn repeated_new_keeps_exit_7_on_any_host_error_and_accepts_receipt() {
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let create_req = with_version(
        serde_json::to_value(Request::create_thread(
            "/replaced".into(),
            &model,
            "req-repeat".into(),
            None,
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let make_new = |request_id: Option<&str>| Command::New {
        checkout: Some("/replaced".into()),
        harness: None,
        model: Some(model.clone()),
        mode: None,
        thinking: None,
        request_id: request_id.map(str::to_owned),
    };
    for code in [
        "invalid_request",
        "checkout_missing",
        "not_found",
        "conflict",
        "permission_denied",
        "model_unavailable",
        "internal",
    ] {
        let line = rejected(code);
        let failure = current(make_new(Some("req-repeat")), create_req.clone(), &line)
            .0
            .unwrap_err();
        assert_eq!(failure.code, 7, "{code}");
        assert!(
            failure.message.contains("still unknown"),
            "{code}: {}",
            failure.message
        );
        assert!(failure.message.contains("req-repeat"), "{code}");
        assert!(
            failure.message.contains("--socket /run/plait/host.sock"),
            "{code}: {}",
            failure.message
        );
        assert_eq!(failure.line.unwrap(), line.as_bytes(), "{code}");
    }

    // A host receipt on a repeated `new` is accepted (exit 0).
    let receipt = thread_reply("t-orig", "faux", "faux-1", None);
    let (result, output) = current(make_new(Some("req-repeat")), create_req, &receipt);
    result.unwrap();
    assert_eq!(output, receipt.as_bytes());

    // A first attempt without --request-id still maps `invalid_request` to exit 2.
    let client = Script(RefCell::new(VecDeque::from([
        (json!({"op":"host_info"}), Ok(info(7))),
        (
            with_version(
                serde_json::to_value(Request::create_thread(
                    "/replaced".into(),
                    &model,
                    "gen-1".into(),
                    None,
                    HarnessId::Pi,
                    7,
                ))
                .unwrap(),
                7,
            ),
            Ok(rejected("invalid_request")),
        ),
    ])));
    let mut out = Output {
        writer: Vec::new(),
        json: true,
    };
    let failure = execute(
        &client,
        make_new(None),
        Path::new(TEST_SOCKET),
        Some("gen-1"),
        &mut out,
    )
    .unwrap_err();
    assert_eq!(failure.code, 2);
}

#[test]
fn repeat_line_always_includes_exact_socket_for_home_and_non_utf8_paths() {
    let vars = |entries: &[(&str, OsString)]| {
        let entries: Vec<(String, OsString)> = entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect();
        move |key: &str| {
            entries
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
        }
    };
    assert_eq!(
        resolve_socket(
            Some(PathBuf::from("/flag/host.sock")),
            vars(&[
                ("PLAIT_SOCKET", OsString::from("/env/host.sock")),
                ("HOME", OsString::from("/home/u")),
            ]),
        )
        .unwrap(),
        PathBuf::from("/flag/host.sock")
    );
    assert_eq!(
        resolve_socket(
            None,
            vars(&[
                ("PLAIT_SOCKET", OsString::from("/env/host.sock")),
                ("PLAIT_HOST_STORE", OsString::from("/store")),
                ("HOME", OsString::from("/home/u")),
            ]),
        )
        .unwrap(),
        PathBuf::from("/env/host.sock")
    );
    assert_eq!(
        resolve_socket(
            None,
            vars(&[
                ("PLAIT_HOST_STORE", OsString::from("/store")),
                ("HOME", OsString::from("/home/u")),
            ]),
        )
        .unwrap(),
        PathBuf::from("/store/host.sock")
    );
    // A HOME-derived socket always appears in the repeat line so pasting under another HOME cannot switch hosts.
    let home_socket = resolve_socket(None, vars(&[("HOME", OsString::from("/tmp/a"))])).unwrap();
    assert_eq!(
        home_socket,
        PathBuf::from("/tmp/a/.local/share/plait/host.sock")
    );
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let create_req = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &model,
            "req-home".into(),
            None,
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let failure = scripted_results(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: Some(model.clone()),
            mode: None,
            thinking: None,
            request_id: Some("req-home".into()),
        },
        vec![
            (json!({"op":"host_info"}), Ok(info(7))),
            (create_req.clone(), Ok(String::new())),
        ],
        &home_socket,
        true,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /tmp/a/.local/share/plait/host.sock new --checkout /repo --model faux/faux-1 --request-id req-home --json"
        ),
        "{}",
        failure.message
    );

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;

        let raw_socket = PathBuf::from(OsString::from_vec(b"/tmp/bad\xff/host.sock".to_vec()));
        let resolved = resolve_socket(Some(raw_socket.clone()), vars(&[])).unwrap();
        assert_eq!(resolved, raw_socket);
        let failure = scripted_results(
            Command::New {
                checkout: Some("/repo".into()),
                harness: None,
                model: Some(model.clone()),
                mode: None,
                thinking: None,
                request_id: Some("req-home".into()),
            },
            vec![
                (json!({"op":"host_info"}), Ok(info(7))),
                (create_req.clone(), Ok(String::new())),
            ],
            &resolved,
            true,
        )
        .0
        .unwrap_err();
        assert_eq!(failure.code, 7);
        assert!(!failure.message.contains('\u{fffd}'), "{}", failure.message);
        assert!(
            failure
                .message
                .contains("--socket '/tmp/bad'\"$(printf '\\377')\"'/host.sock'"),
            "{}",
            failure.message
        );

        let raw_home = OsString::from_vec(b"/tmp/h\xfe\xff".to_vec());
        let resolved_home = resolve_socket(None, vars(&[("HOME", raw_home)])).unwrap();
        let failure = scripted_results(
            Command::New {
                checkout: Some("/repo".into()),
                harness: None,
                model: Some(model),
                mode: None,
                thinking: None,
                request_id: Some("req-home".into()),
            },
            vec![
                (json!({"op":"host_info"}), Ok(info(7))),
                (create_req, Ok(String::new())),
            ],
            &resolved_home,
            true,
        )
        .0
        .unwrap_err();
        assert_eq!(failure.code, 7);
        assert!(!failure.message.contains('\u{fffd}'), "{}", failure.message);
        assert!(
            failure.message.contains(
                "--socket '/tmp/h'\"$(printf '\\376\\377')\"'/.local/share/plait/host.sock'"
            ),
            "{}",
            failure.message
        );
    }
}

#[test]
fn send_literal_text_is_quoted_safely_for_posix_shells() {
    let tricky = "it's $(rm -rf /) $HOME `id` \"q\"\nline2";
    let (result, _) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text(tricky.into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        with_version(
            serde_json::to_value(Request::submit(
                "t1".into(),
                "r1".into(),
                tricky.into(),
                Some(ApprovalMode::Ask),
            ))
            .unwrap(),
            7,
        ),
        "",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock send t1 --request-id r1 --json 'it'\\''s $(rm -rf /) $HOME `id` \"q\"\nline2'"
        ),
        "{}",
        failure.message
    );

    let (result, _) = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("-it's".into()),
            queue: false,
            request_id: Some("r2".into()),
        },
        with_version(
            serde_json::to_value(Request::submit(
                "t1".into(),
                "r2".into(),
                "-it's".into(),
                Some(ApprovalMode::Ask),
            ))
            .unwrap(),
            7,
        ),
        "",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock send t1 --request-id r2 --json -- '-it'\\''s'"
        ),
        "{}",
        failure.message
    );
}

#[test]
fn stop_human_output_omits_approval_mode_or_harness_not_in_reply() {
    let stop_snapshot = |extra: Value| {
        let mut thread = json!({
            "id": "t1",
            "checkout": "/repo",
            "model": {"provider": "faux", "model_id": "faux-1"},
            "status": "stopped",
            "messages": [],
            "live_text": "",
            "tools": [],
            "pending_approval": null,
            "error": null,
            "truncated": false
        });
        if let Some(map) = extra.as_object() {
            thread.as_object_mut().unwrap().extend(map.clone());
        }
        json!({"ok": true, "result": {"thread": thread}}).to_string() + "\n"
    };

    // 1. Protocol 1 reply omits both harness and approval_mode: print neither.
    let (result, bytes) = scripted_output(
        Command::Stop("t1".into()),
        vec![
            (json!({"op":"host_info"}), info(1)),
            (
                json!({"op":"stop","thread_id":"t1"}),
                stop_snapshot(json!({})),
            ),
        ],
        false,
    );
    result.unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("t1  Stopped  /repo"), "{text}");
    assert!(!text.contains("Approval"), "{text}");
    assert!(!text.contains("Harness"), "{text}");

    // 2. Codex thread in full_access: print Codex harness/mode, never Approval ask.
    let (result, bytes) = scripted_output(
        Command::Stop("t1".into()),
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"stop","thread_id":"t1","protocol_version":7}),
                stop_snapshot(json!({
                    "approval_mode": "ask",
                    "harness": {"id": "codex", "version": "0.169.0", "mode": "full_access", "reported": null}
                })),
            ),
        ],
        false,
    );
    result.unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("Harness Codex"), "{text}");
    assert!(text.contains("Mode full_access"), "{text}");
    assert!(!text.contains("Approval"), "{text}");

    // 3. Pi thread with auto approval: print Pi and Approval auto.
    let (result, bytes) = scripted_output(
        Command::Stop("t1".into()),
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"stop","thread_id":"t1","protocol_version":7}),
                stop_snapshot(json!({
                    "approval_mode": "auto",
                    "harness": {"id": "pi", "version": null, "mode": null, "reported": null}
                })),
            ),
        ],
        false,
    );
    result.unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("Harness Pi"), "{text}");
    assert!(text.contains("Approval auto"), "{text}");
}

#[test]
fn writes_use_negotiated_version_at_or_above_host_minimum() {
    let host = |min: u32, max: u32| {
        let mut reply: Value = serde_json::from_str(&info(max)).unwrap();
        reply["result"]["protocol_min"] = json!(min);
        (json!({"op":"host_info"}), reply.to_string() + "\n")
    };
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let submit_reply =
        "{\"ok\":true,\"result\":{\"thread_id\":\"t1\",\"request_id\":\"r1\",\"accepted\":true}}\n";

    // Host advertising 4..=5 negotiates 5; every write sends protocol_version 5.
    let expected_new = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &model,
            "r1".into(),
            None,
            HarnessId::Pi,
            5,
        ))
        .unwrap(),
        5,
    );
    scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: Some(model),
            mode: None,
            thinking: None,
            request_id: Some("r1".into()),
        },
        vec![
            host(4, 5),
            (expected_new, thread_reply("t1", "faux", "faux-1", None)),
        ],
    )
    .0
    .unwrap();

    let expected_send = with_version(
        serde_json::to_value(Request::submit(
            "t1".into(),
            "r1".into(),
            "hi".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        5,
    );
    scripted(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        vec![host(4, 5), (expected_send, submit_reply.into())],
    )
    .0
    .unwrap();

    let expected_queue = with_version(
        serde_json::to_value(Request::submit_when_busy(
            "t1".into(),
            "r1".into(),
            "hi".into(),
            ApprovalMode::Ask,
            QueueMode::FollowUp,
        ))
        .unwrap(),
        5,
    );
    scripted(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: true,
            request_id: Some("r1".into()),
        },
        vec![host(4, 5), (expected_queue, submit_reply.into())],
    )
    .0
    .unwrap();

    scripted(
        Command::Stop("t1".into()),
        vec![
            host(4, 5),
            (
                json!({"op":"stop","thread_id":"t1","protocol_version":5}),
                thread_reply_with_status("t1", "faux", "faux-1", None, "stopped"),
            ),
        ],
    )
    .0
    .unwrap();

    // Host advertising 8..=9 rejects versioned writes with exit 5 before sending.
    for cmd in [
        Command::Stop("t1".into()),
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: None,
        },
    ] {
        assert_eq!(scripted(cmd, vec![host(8, 9)]).0.unwrap_err().code, 5);
    }
}

#[test]
fn broken_stdout_after_unknown_outcome_prints_recovery_first_and_exits_7() {
    struct BrokenPipe;
    impl Write for BrokenPipe {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken pipe"))
        }
    }

    let failure = Failure {
        code: 7,
        message: "Outcome unknown: internal: failed\nRequest ID: r1\nRepeat: plait send t1 --request-id r1 --json hi"
            .into(),
        line: Some(rejected("internal").into_bytes()),
    };
    let mut stderr = Vec::new();
    let code = report_failure(failure, true, &mut BrokenPipe, &mut stderr);
    assert_eq!(code, 7);
    let err = String::from_utf8(stderr).unwrap();
    let recovery_pos = err
        .find("Request ID: r1")
        .expect("missing recovery ID in stderr");
    let pipe_pos = err
        .find("broken pipe")
        .expect("missing broken pipe note in stderr");
    assert!(recovery_pos < pipe_pos, "{err}");

    let mut stderr = Vec::new();
    let non_unknown = Failure {
        code: 3,
        message: "not_found: missing".into(),
        line: Some(rejected("not_found").into_bytes()),
    };
    assert_eq!(
        report_failure(non_unknown, true, &mut BrokenPipe, &mut stderr),
        1
    );
}

#[test]
fn invalid_ids_in_write_replies_exit_7_with_recovery_line() {
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let create_req = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &model,
            "req-bad-id".into(),
            None,
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let long_id = "x".repeat(129);
    for bad in ["", "bad id", "a/b", long_id.as_str()] {
        let (result, output) = current(
            Command::New {
                checkout: Some("/repo".into()),
                harness: None,
                model: Some(model.clone()),
                mode: None,
                thinking: None,
                request_id: Some("req-bad-id".into()),
            },
            create_req.clone(),
            &thread_reply(bad, "faux", "faux-1", None),
        );
        let failure = result.unwrap_err();
        assert_eq!(failure.code, 7, "{bad:?}");
        assert!(output.is_empty(), "{bad:?}");
        assert!(failure.message.contains("Request ID: req-bad-id"));
    }

    // Invalid thread_id echoed back by submit or stop is also rejected as exit 7.
    let (result, output) = current(
        Command::Send {
            thread: "bad id".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        with_version(
            serde_json::to_value(Request::submit(
                "bad id".into(),
                "r1".into(),
                "hi".into(),
                Some(ApprovalMode::Ask),
            ))
            .unwrap(),
            7,
        ),
        "{\"ok\":true,\"result\":{\"thread_id\":\"bad id\",\"request_id\":\"r1\",\"accepted\":true}}\n",
    );
    assert_eq!(result.unwrap_err().code, 7);
    assert!(output.is_empty());

    let (result, output) = current(
        Command::Stop("bad id".into()),
        json!({"op":"stop","thread_id":"bad id","protocol_version":7}),
        &thread_reply_with_status("bad id", "faux", "faux-1", None, "stopped"),
    );
    assert_eq!(result.unwrap_err().code, 7);
    assert!(output.is_empty());

    let (result, output) = current(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: Some("c1".into()),
        },
        json!({"op":"run_automation_now","id":"a1","request_id":"c1"}),
        "{\"ok\":true,\"result\":{\"occurrence\":{\"automation_id\":\"a1\",\"request_id\":\"bad id\",\"due\":10,\"outcome\":\"pending\"}}}\n",
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(output.is_empty());
    assert!(failure.message.contains("Click ID: c1"));
}

#[test]
fn preflight_uses_real_generated_request_id_for_size_bound() {
    let text = "a".repeat(65_475);
    let mut cmd = parse(&["send", "t", &text], None).unwrap().command;
    let err = preflight(&mut cmd, Cursor::new(b"")).unwrap_err();
    assert_eq!(err.code, 2);

    let mut small = parse(&["send", "t", "hello"], None).unwrap().command;
    let generated = preflight(&mut small, Cursor::new(b"")).unwrap().unwrap();
    assert!(plait_protocol::host::valid_id(&generated));

    // The exact ID generated in preflight is sent on the wire by execute.
    let expected = with_version(
        serde_json::to_value(Request::submit(
            "t".into(),
            generated.clone(),
            "hello".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        7,
    );
    let reply = format!(
        "{{\"ok\":true,\"result\":{{\"thread_id\":\"t\",\"request_id\":\"{generated}\",\"accepted\":true}}}}\n"
    );
    let client = Script(RefCell::new(VecDeque::from([
        (json!({"op":"host_info"}), Ok(info(7))),
        (expected, Ok(reply)),
    ])));
    let mut out = Output {
        writer: Vec::new(),
        json: true,
    };
    execute(
        &client,
        small,
        Path::new(TEST_SOCKET),
        Some(&generated),
        &mut out,
    )
    .unwrap();
}

#[test]
fn repeated_writes_exit_7_with_recovery_line_on_negotiation_and_pre_request_errors() {
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let internal = rejected("internal");

    // host_info returning `internal` on a repeated `new` keeps exit 7 and prints the repeat line.
    let (result, output) = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: Some(model.clone()),
            mode: None,
            thinking: None,
            request_id: Some("req-repeat".into()),
        },
        vec![(json!({"op":"host_info"}), internal.clone())],
    );
    let failure = result.unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(output.is_empty());
    assert!(
        failure.message.contains("still unknown"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("Request ID: req-repeat"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock new --checkout /repo --model faux/faux-1 --request-id req-repeat --json"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), internal.as_bytes());

    // A first attempt without --request-id still maps host_info `internal` to exit 1.
    let failure = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: Some(model),
            mode: None,
            thinking: None,
            request_id: None,
        },
        vec![(json!({"op":"host_info"}), internal.clone())],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 1);

    // Pre-request model resolution failure on a repeated `new` without --model also exits 7.
    let failure = scripted(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: None,
            mode: None,
            thinking: None,
            request_id: Some("req-nomodel".into()),
        },
        vec![
            (json!({"op":"host_info"}), info(7)),
            (
                json!({"op":"status","protocol_version":7}),
                internal.clone(),
            ),
        ],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(failure.message.contains("Request ID: req-nomodel"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock new --checkout /repo --request-id req-nomodel --json"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), internal.as_bytes());

    // Transport failure during negotiation or before sending a repeated `send` exits 7.
    let failure = scripted_results(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("r1".into()),
        },
        vec![(
            json!({"op":"host_info"}),
            Err(Error::Transport("cannot connect".into())),
        )],
        Path::new(TEST_SOCKET),
        true,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(failure.message.contains("Request ID: r1"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock send t1 --request-id r1 --json hi"
        ),
        "{}",
        failure.message
    );

    // host_info returning `internal` on a repeated `automation run` exits 7 with click ID and repeat line.
    let failure = scripted(
        Command::AutomationRun {
            id: "a1".into(),
            click_id: Some("c1".into()),
        },
        vec![(json!({"op":"host_info"}), internal.clone())],
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(failure.message.contains("Click ID: c1"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock automation run a1 --click-id c1 --json"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), internal.as_bytes());
}

#[test]
fn stop_rejects_busy_thread_statuses_as_exit_7_with_show_guidance() {
    for busy_status in ["running", "awaiting_approval"] {
        let (result, output) = current(
            Command::Stop("t-run".into()),
            json!({"op":"stop","thread_id":"t-run","protocol_version":7}),
            &thread_reply_with_status("t-run", "faux", "faux-1", None, busy_status),
        );
        let failure = result.unwrap_err();
        assert_eq!(failure.code, 7, "{busy_status}");
        assert!(output.is_empty(), "{busy_status}");
        assert!(failure.line.is_none(), "{busy_status}");
        assert!(failure.message.contains("t-run"), "{}", failure.message);
        assert!(
            failure
                .message
                .contains("plait --socket /run/plait/host.sock show t-run --json"),
            "{}",
            failure.message
        );
    }

    let stopped = thread_reply_with_status("t-run", "faux", "faux-1", None, "stopped");
    let (result, output) = current(
        Command::Stop("t-run".into()),
        json!({"op":"stop","thread_id":"t-run","protocol_version":7}),
        &stopped,
    );
    result.unwrap();
    assert_eq!(output, stopped.as_bytes());
}

#[test]
fn busy_on_repeated_new_or_send_keeps_exit_7_with_reason_and_repeat_line() {
    let busy = rejected("busy");
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let create_req = with_version(
        serde_json::to_value(Request::create_thread(
            "/repo".into(),
            &model,
            "req-drain".into(),
            None,
            HarnessId::Pi,
            7,
        ))
        .unwrap(),
        7,
    );
    let failure = current(
        Command::New {
            checkout: Some("/repo".into()),
            harness: None,
            model: Some(model),
            mode: None,
            thinking: None,
            request_id: Some("req-drain".into()),
        },
        create_req,
        &busy,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure
            .message
            .contains("Outcome of the first attempt is still unknown"),
        "{}",
        failure.message
    );
    assert!(failure.message.contains("Request ID: req-drain"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock new --checkout /repo --model faux/faux-1 --request-id req-drain --json"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), busy.as_bytes());

    let submit_req = with_version(
        serde_json::to_value(Request::submit(
            "t1".into(),
            "req-send-drain".into(),
            "hi".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        7,
    );
    let failure = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::Text("hi".into()),
            queue: false,
            request_id: Some("req-send-drain".into()),
        },
        submit_req,
        &busy,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure
            .message
            .contains("Outcome of the first attempt is still unknown"),
        "{}",
        failure.message
    );
    assert!(failure.message.contains("Request ID: req-send-drain"));
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock send t1 --request-id req-send-drain --json hi"
        ),
        "{}",
        failure.message
    );
    assert_eq!(failure.line.unwrap(), busy.as_bytes());

    let stdin_req = with_version(
        serde_json::to_value(Request::submit(
            "t1".into(),
            "req-stdin-drain".into(),
            "secret".into(),
            Some(ApprovalMode::Ask),
        ))
        .unwrap(),
        7,
    );
    let failure = current(
        Command::Send {
            thread: "t1".into(),
            message: Message::StdinText("secret".into()),
            queue: false,
            request_id: Some("req-stdin-drain".into()),
        },
        stdin_req,
        &busy,
    )
    .0
    .unwrap_err();
    assert_eq!(failure.code, 7);
    assert!(
        failure
            .message
            .contains("Outcome of the first attempt is still unknown"),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains(
            "Repeat: plait --socket /run/plait/host.sock send t1 --request-id req-stdin-drain --json -"
        ),
        "{}",
        failure.message
    );
    assert!(
        failure.message.contains("Pipe the same message again."),
        "{}",
        failure.message
    );
    assert!(!failure.message.contains("secret"), "{}", failure.message);
    assert_eq!(failure.line.unwrap(), busy.as_bytes());
}
