//! The command and desktop client reading and writing through the same local host.
#![cfg(unix)]

use plait_client::host::{
    Client, DefaultReply, ModelChoice, Request, ThreadReply, harness::HarnessId, release,
};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct DropReplyProxy {
    dir: PathBuf,
    socket: PathBuf,
    drop_op: Arc<Mutex<Option<&'static str>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl DropReplyProxy {
    fn start(real_socket: PathBuf) -> Self {
        let dir = plait_test_support::socket_temp_dir().join(format!(
            "proxy-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let socket = dir.join("host.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
        let drop_op = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let drop_ref = Arc::clone(&drop_op);
        let stop_ref = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            while !stop_ref.load(Ordering::Relaxed) {
                let Ok((mut client, _)) = listener.accept() else {
                    break;
                };
                if stop_ref.load(Ordering::Relaxed) {
                    break;
                }
                let mut request_line = String::new();
                let read = BufReader::new(client.try_clone().unwrap())
                    .read_line(&mut request_line)
                    .unwrap_or(0);
                if read == 0 {
                    continue;
                }
                let op = serde_json::from_str::<Value>(&request_line)
                    .ok()
                    .and_then(|v| v["op"].as_str().map(str::to_owned));
                let mut upstream = UnixStream::connect(&real_socket).unwrap();
                upstream.write_all(request_line.as_bytes()).unwrap();
                let mut reply_line = String::new();
                BufReader::new(upstream).read_line(&mut reply_line).unwrap();
                let should_drop = {
                    let mut armed = drop_ref.lock().unwrap();
                    if armed.as_deref() == op.as_deref() {
                        *armed = None;
                        true
                    } else {
                        false
                    }
                };
                if !should_drop {
                    let _ = client.write_all(reply_line.as_bytes());
                }
            }
        });
        Self {
            dir,
            socket,
            drop_op,
            stop,
            worker: Some(worker),
        }
    }

    fn drop_next(&self, op: &'static str) {
        *self.drop_op.lock().unwrap() = Some(op);
    }
}

impl Drop for DropReplyProxy {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = UnixStream::connect(&self.socket);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn start_host(root: &Path, store: &Path) -> (Host, PathBuf, Client) {
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/test/fixture.ts");
    let mut host = Host(
        Command::new(env!("CARGO_BIN_EXE_plait-host"))
            .args(["run", "--store"])
            .arg(store)
            .arg("--runtime")
            .arg(runtime)
            .env("HOME", root)
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let socket = store.join("host.sock");
    let client = Client::local(Some(socket.clone())).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        match release::host_info(&client) {
            Ok(_) => break,
            Err(error) => {
                assert!(
                    host.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
                    "host did not start: {error}"
                );
                std::thread::sleep(Duration::from_millis(40));
            }
        }
    }
    (host, socket, client)
}

fn run_cli(
    args: &[&str],
    cwd: &Path,
    socket: &Path,
    stdin_bytes: Option<&[u8]>,
    in_run: bool,
    thread: Option<&str>,
) -> Output {
    // Cargo only supplies CARGO_BIN_EXE for binaries owned by this package.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plait-cli/Cargo.toml");
    let mut cmd = Command::new(env!("CARGO"));
    cmd.args(["run", "--quiet", "--locked", "--manifest-path"])
        .arg(manifest)
        .arg("--")
        .args(args)
        .current_dir(cwd)
        .env("PLAIT_SOCKET", socket)
        .env_remove("PLAIT_RUN")
        .env_remove("PLAIT_THREAD_ID")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if in_run {
        cmd.env("PLAIT_RUN", "1");
    }
    if let Some(thread) = thread {
        cmd.env("PLAIT_THREAD_ID", thread);
    }
    if let Some(bytes) = stdin_bytes {
        cmd.stdin(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(bytes);
        child.wait_with_output().unwrap()
    } else {
        cmd.stdin(Stdio::null());
        cmd.output().unwrap()
    }
}

fn cli(command: &str, cwd: &Path, socket: &Path, thread: &str) -> Vec<Value> {
    let result = run_cli(&[command, "--json"], cwd, socket, None, true, Some(thread));
    assert!(
        result.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stdout.ends_with(b"\n"));
    serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn extract_request_id(stderr: &str) -> String {
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("Request ID: "))
        .expect("missing Request ID line in stderr")
        .trim()
        .to_owned()
}

#[test]
fn cli_lists_101_threads_and_shows_a_thread_created_through_the_host() {
    let root = plait_test_support::temp_dir();
    let store = root.join("store");
    let repo = root.join("repo");
    let cwd = repo.join("nested");
    fs::create_dir_all(&cwd).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    let (_host, socket, client) = start_host(&root, &store);
    let model = ModelChoice {
        provider: "faux".into(),
        model_id: "faux-1".into(),
    };
    let mut created = Vec::new();
    for index in 0..101 {
        let request = Request::create_thread(
            repo.clone(),
            &model,
            format!("cli-interop-{index}"),
            None,
            HarnessId::Pi,
            1,
        );
        let reply: ThreadReply = client.request(&request).unwrap();
        created.push(reply.thread.id);
    }
    let id = &created[0];
    let pages = cli("threads", &cwd, &socket, id);
    assert_eq!(pages.len(), 2);
    let mut listed = Vec::new();
    for page in &pages {
        assert_eq!(page["ok"], true);
        for row in page["result"]["threads"].as_array().unwrap() {
            listed.push(row["id"].as_str().unwrap());
        }
    }
    assert_eq!(listed.len(), created.len());
    assert_eq!(
        listed.into_iter().collect::<HashSet<_>>(),
        created.iter().map(String::as_str).collect()
    );
    let snapshots = cli("show", &cwd, &socket, id);
    let [shown] = snapshots.as_slice() else {
        panic!("expected one snapshot")
    };
    assert_eq!(shown["ok"], true);
    assert_eq!(shown["result"]["thread"]["id"], id.as_str());
    assert_eq!(
        shown["result"]["thread"]["checkout"],
        repo.to_str().unwrap()
    );
}

#[test]
fn cli_writes_recover_lost_replies_and_enforce_run_and_size_guards() {
    let root = plait_test_support::temp_dir();
    let store = root.join("store");
    let repo = root.join("repo");
    fs::create_dir_all(&repo).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .arg(&repo)
            .status()
            .unwrap()
            .success()
    );
    let (_host, socket, client) = start_host(&root, &store);
    let _: DefaultReply = client
        .request(&Request::SetDefaultModel {
            provider: "faux".into(),
            model_id: "faux-1".into(),
        })
        .unwrap();
    let proxy = DropReplyProxy::start(socket.clone());

    // 1. `new` resolves the default model; a reply lost after sending exits 7
    //    with the repeat line, and repeating returns the original thread without creating a second.
    proxy.drop_next("create_thread");
    let repo_str = repo.to_str().unwrap();
    let lost_new = run_cli(
        &["new", "--checkout", repo_str, "--json"],
        &repo,
        &proxy.socket,
        None,
        false,
        None,
    );
    assert_eq!(lost_new.status.code(), Some(7));
    assert!(lost_new.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&lost_new.stderr);
    let create_req_id = extract_request_id(&stderr);
    assert!(
        stderr.contains(&format!("--socket {}", proxy.socket.display()))
            || stderr.contains(&format!("--socket '{}'", proxy.socket.display())),
        "{stderr}"
    );
    assert!(stderr.contains("--model faux/faux-1"), "{stderr}");
    assert!(
        stderr.contains(&format!("--request-id {create_req_id}")),
        "{stderr}"
    );

    let repeated_new = run_cli(
        &[
            "new",
            "--checkout",
            repo_str,
            "--model",
            "faux/faux-1",
            "--request-id",
            &create_req_id,
            "--json",
        ],
        &repo,
        &socket,
        None,
        false,
        None,
    );
    assert!(
        repeated_new.status.success(),
        "{}",
        String::from_utf8_lossy(&repeated_new.stderr)
    );
    let created: Value = serde_json::from_slice(&repeated_new.stdout).unwrap();
    assert_eq!(created["ok"], true);
    let thread_id = created["result"]["thread"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(created["result"]["thread"]["status"], "idle");
    assert_eq!(created["result"]["thread"]["model"]["provider"], "faux");
    assert_eq!(created["result"]["thread"]["model"]["model_id"], "faux-1");

    // Verify only one thread was created on the host.
    let pages = cli("threads", &repo, &socket, &thread_id);
    assert_eq!(pages[0]["result"]["threads"].as_array().unwrap().len(), 1);

    // 2. `send` from stdin with a reply lost after sending exits 7, and repeating
    //    with the same --request-id returns the original acceptance receipt.
    proxy.drop_next("submit");
    let body = b"Hello from plait cli stdin\n";
    let lost_send = run_cli(
        &["send", &thread_id, "-", "--json"],
        &repo,
        &proxy.socket,
        Some(body),
        false,
        None,
    );
    assert_eq!(lost_send.status.code(), Some(7));
    assert!(lost_send.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&lost_send.stderr);
    let send_req_id = extract_request_id(&stderr);
    assert!(
        stderr.contains(&format!("--socket {}", proxy.socket.display()))
            || stderr.contains(&format!("--socket '{}'", proxy.socket.display())),
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("--request-id {send_req_id} --json -")),
        "{stderr}"
    );
    assert!(stderr.contains("Pipe the same message again."), "{stderr}");
    assert!(!stderr.contains("Hello from plait cli stdin"), "{stderr}");

    let repeated_send = run_cli(
        &[
            "send",
            &thread_id,
            "-",
            "--request-id",
            &send_req_id,
            "--json",
        ],
        &repo,
        &socket,
        Some(body),
        false,
        None,
    );
    assert!(
        repeated_send.status.success(),
        "{}",
        String::from_utf8_lossy(&repeated_send.stderr)
    );
    let accepted: Value = serde_json::from_slice(&repeated_send.stdout).unwrap();
    assert_eq!(accepted["ok"], true);
    assert_eq!(accepted["result"]["accepted"], true);
    assert_eq!(accepted["result"]["thread_id"], thread_id.as_str());
    assert_eq!(accepted["result"]["request_id"], send_req_id.as_str());

    // 3. `stop` succeeds against the real host.
    let stopped = run_cli(
        &["stop", &thread_id, "--json"],
        &repo,
        &socket,
        None,
        false,
        None,
    );
    assert!(
        stopped.status.success(),
        "{}",
        String::from_utf8_lossy(&stopped.stderr)
    );
    let stop_reply: Value = serde_json::from_slice(&stopped.stdout).unwrap();
    assert_eq!(stop_reply["ok"], true);
    assert_eq!(stop_reply["result"]["thread"]["id"], thread_id.as_str());
    assert_eq!(stop_reply["result"]["thread"]["status"], "stopped");
    assert_eq!(stop_reply["result"]["thread"]["harness"]["id"], "pi");

    // 4. Oversized stdin (> 64 KiB) fails with exit 2 before sending.
    let huge = vec![b'x'; 64 * 1024 + 1];
    let too_big = run_cli(
        &["send", &thread_id, "-", "--json"],
        &repo,
        &socket,
        Some(&huge),
        false,
        None,
    );
    assert_eq!(too_big.status.code(), Some(2));
    assert!(too_big.stdout.is_empty());

    // 5. Inside PLAIT_RUN, all four write commands exit 6 before contacting any host.
    let missing_socket = root.join("does-not-exist.sock");
    for args in [
        vec!["new", "--checkout", repo_str],
        vec!["send", &thread_id, "hi"],
        vec!["stop", &thread_id],
        vec!["automation", "run", "auto-1"],
    ] {
        let blocked = run_cli(&args, &repo, &missing_socket, None, true, Some(&thread_id));
        assert_eq!(blocked.status.code(), Some(6), "{args:?}");
    }

    // 6. Repeating `new` after the checkout directory is replaced by a regular file
    //    keeps exit 7 (still unknown) even though the host returns `invalid_request`.
    let replaced = root.join("replaced");
    fs::create_dir_all(&replaced).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .arg(&replaced)
            .status()
            .unwrap()
            .success()
    );
    let replaced_str = replaced.to_str().unwrap();
    proxy.drop_next("create_thread");
    let lost_replaced = run_cli(
        &["new", "--checkout", replaced_str, "--json"],
        &repo,
        &proxy.socket,
        None,
        false,
        None,
    );
    assert_eq!(lost_replaced.status.code(), Some(7));
    let replaced_req_id = extract_request_id(&String::from_utf8_lossy(&lost_replaced.stderr));
    fs::remove_dir_all(&replaced).unwrap();
    fs::write(&replaced, b"replaced with a file").unwrap();

    let repeated_replaced = run_cli(
        &[
            "new",
            "--checkout",
            replaced_str,
            "--model",
            "faux/faux-1",
            "--request-id",
            &replaced_req_id,
            "--json",
        ],
        &repo,
        &socket,
        None,
        false,
        None,
    );
    assert_eq!(repeated_replaced.status.code(), Some(7));
    let stderr = String::from_utf8_lossy(&repeated_replaced.stderr);
    assert!(stderr.contains("still unknown"), "{stderr}");
    assert!(stderr.contains(&replaced_req_id), "{stderr}");
    let envelope: Value = serde_json::from_slice(&repeated_replaced.stdout).unwrap();
    assert_eq!(envelope["ok"], false);
    assert_eq!(envelope["error"]["code"], "invalid_request");
}
