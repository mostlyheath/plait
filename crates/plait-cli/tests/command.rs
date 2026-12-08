use std::process::{Command, Output};

fn offline(args: &[&str], in_run: bool) -> Output {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_plait-cli"));
    cli.args(args)
        .env_remove("PLAIT_THREAD_ID")
        .env_remove("PLAIT_RUN")
        .env("PLAIT_SOCKET", "/dev/null/host.sock");
    if in_run {
        cli.env("PLAIT_RUN", "1");
    }
    cli.output().unwrap()
}

#[test]
fn run_allowlist_is_checked_before_contacting_the_host() {
    for words in [
        &["new", "--model", "p/m"][..],
        &["send", "t", "-", "--queue"],
        &["stop", "t"],
        &["automation", "run", "a", "--click-id", "c"],
        &["automation", "show", "a"],
        &["unknown"],
    ] {
        let output = offline(words, true);
        assert_eq!(output.status.code(), Some(6), "{words:?}");
        assert_eq!(
            output.stderr,
            b"plait: A run cannot start or stop work yet.\n"
        );
        assert!(output.stdout.is_empty());
    }
    for words in [
        &["status"][..],
        &["threads"],
        &["show", "t"],
        &["watch", "t", "--json"],
        &["automations"],
    ] {
        assert_eq!(offline(words, true).status.code(), Some(5), "{words:?}");
    }
}

#[test]
fn command_help_precedes_host_lookup_and_positional_arguments() {
    for flag in ["--help", "-h"] {
        for prefix in [
            "status",
            "threads",
            "show",
            "watch",
            "automations",
            "automation show",
            "automation run",
            "new",
            "send",
            "stop",
        ] {
            let mut args: Vec<_> = prefix.split_whitespace().collect();
            args.push(flag);
            let output = offline(&args, true);
            assert!(output.status.success(), "{args:?}");
            assert!(
                String::from_utf8(output.stdout)
                    .unwrap()
                    .starts_with(&format!("Usage: plait {prefix} "))
            );
            assert!(output.stderr.is_empty());
        }
        assert!(offline(&[flag], false).status.success());
    }
}

#[test]
fn encoded_request_size_precedes_host_negotiation() {
    use plait_protocol::host::{REQUEST_LIMIT, automations};
    let empty = automations::Request::GetAutomation { id: String::new() };
    let available = REQUEST_LIMIT - serde_json::to_vec(&empty).unwrap().len() - 1;
    let mut id = "a".repeat(available);
    assert_eq!(
        offline(&["automation", "show", &id], false).status.code(),
        Some(5)
    );
    id.push('a');
    let output = offline(&["automation", "show", &id], false);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr).unwrap().contains("64 KiB"));
    // Escaped bytes count even when the argument itself fits.
    let escaped = "\"".repeat(REQUEST_LIMIT / 2);
    for cmd in ["show", "watch"] {
        assert_eq!(
            offline(&[cmd, &escaped, "--json"], false).status.code(),
            Some(2)
        );
    }
}

#[test]
fn a_repeat_that_fails_its_own_checks_keeps_exit_7_and_the_repeat_line() {
    // Empty standard input fails the message check before any host contact,
    // but the first attempt's outcome is still unknown.
    let output = offline(&["send", "t1", "-", "--request-id", "r1"], false);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(7), "{stderr}");
    assert!(stderr.contains("still unknown"), "{stderr}");
    assert!(stderr.contains("--request-id r1"), "{stderr}");
    assert!(stderr.contains("Pipe the same message again."), "{stderr}");
}

#[test]
fn a_repeat_without_a_socket_keeps_exit_7_and_the_id() {
    let output = Command::new(env!("CARGO_BIN_EXE_plait-cli"))
        .args(["send", "t1", "hi", "--request-id", "r1"])
        .env_clear()
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(7), "{stderr}");
    assert!(stderr.contains("ID: r1"), "{stderr}");
    assert!(stderr.contains("Restore the socket path"), "{stderr}");
}
