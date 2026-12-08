//! The command and desktop client reading a thread created by the same local host.
#![cfg(unix)]

use plait_client::host::{Client, ModelChoice, Request, ThreadReply, harness::HarnessId, release};
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Host(Child);

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn cli(command: &str, cwd: &Path, socket: &Path, thread: &str) -> Vec<Value> {
    // Cargo only supplies CARGO_BIN_EXE for binaries owned by this package.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plait-cli/Cargo.toml");
    let result = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--locked", "--manifest-path"])
        .arg(manifest)
        .args(["--", command, "--json"])
        .current_dir(cwd)
        .env("PLAIT_SOCKET", socket)
        .env("PLAIT_RUN", "1")
        .env("PLAIT_THREAD_ID", thread)
        .output()
        .unwrap();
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
    let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/test/fixture.ts");
    let mut host = Host(
        Command::new(env!("CARGO_BIN_EXE_plait-host"))
            .args(["run", "--store"])
            .arg(&store)
            .arg("--runtime")
            .arg(runtime)
            .env("HOME", &root)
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
