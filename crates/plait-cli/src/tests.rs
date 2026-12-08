use super::*;
use plait_client::host::Error;
use plait_protocol::host::PROTOCOL_VERSION;
use serde_json::{Value, json};
use std::path::Path;
use std::{cell::RefCell, collections::VecDeque, ffi::OsString};

fn parse(words: &[&str], thread: Option<&str>) -> Result<args::Args, Failure> {
    args::parse(
        words.iter().map(OsString::from),
        thread.map(OsString::from),
        false,
    )
}

#[test]
fn parses_flags_and_only_built_commands() {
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
    for words in [
        vec![],
        vec!["watch", "id"],
        vec!["show"],
        vec!["new"],
        vec!["send", "id"],
        vec!["stop", "id"],
        vec!["automation", "run", "id"],
        vec!["automation", "show"],
        vec!["nope", "--help"],
        vec!["threads", "--all", "--checkout", "/repo"],
        vec!["status", "--all"],
        vec!["threads", "--checkout", "--all"],
        vec!["--socket"],
        vec!["show", "a", "b"],
    ] {
        assert_eq!(parse(&words, None).err().unwrap().code, 2, "{words:?}");
    }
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

struct Script(RefCell<VecDeque<(Value, String)>>);

impl Wire for Script {
    fn lines(
        &self,
        request: &impl serde::Serialize,
    ) -> Result<impl FnMut() -> Result<Vec<u8>, Error>, Error> {
        let (expected, reply) = self.0.borrow_mut().pop_front().expect("unexpected request");
        assert_eq!(serde_json::to_value(request).unwrap(), expected);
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

fn scripted(command: Command, script: Vec<(Value, String)>) -> (Result<(), Failure>, Vec<u8>) {
    scripted_output(command, script, true)
}

fn scripted_output(
    command: Command,
    script: Vec<(Value, String)>,
    json: bool,
) -> (Result<(), Failure>, Vec<u8>) {
    let client = Script(RefCell::new(script.into()));
    let mut out = Output {
        writer: Vec::new(),
        json,
    };
    let result = read(&client, command, &mut out);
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
    // A newer minimum still permits versionless automation reads.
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
