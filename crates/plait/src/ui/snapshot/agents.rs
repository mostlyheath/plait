//! Step 59 exercises real list and detail reads through an in-process host.
use super::*;
use plait_client::host::agents::{Agent, ThreadAgents};
use serde_json::{Value, json};
use std::sync::Mutex;

fn agent(i: usize) -> Value {
    const TASKS: &[&str] = &[
        "Find where frames are dropped",
        "Trace the redraw path",
        "Check the frame budget",
        "Read the timing tests",
        "Inspect the list cache",
        "Compare display scales",
        "Check event delivery",
        "Review the measurements",
    ];
    json!({"id":format!("agent-{i}"),"run":"m3","kind":"agent","state":"running","task":TASKS[i % TASKS.len()],
        "started_at":1,"ended_at":null,"call":format!("tool-{i}"),"parent":null,"name":"Explore",
        "doing":null,"note":null,"model":null,"effort":null,"steps":null,"tokens":null,
        "elapsed_ms":null,"background":null,"harness":null})
}

pub(super) struct Scene {
    pub h: Harness,
    rows: Arc<Mutex<Vec<Value>>>,
    revision: u64,
}

impl Scene {
    pub fn new(repo: &Path, out: Option<&Path>, width: f32, height: f32) -> Self {
        let rows = Arc::new(Mutex::new(Vec::<Value>::new()));
        let reported = rows.clone();
        let client = test_host::TestHost::read_client_with(std::env::temp_dir(), move |request| {
            let rows = reported.lock().unwrap();
            let result = match request["op"].as_str()? {
                "thread_agents" => {
                    json!({"schema":1,"agents":*rows,"before":null,"revision":100,"dropped":0})
                }
                "thread_agent" => {
                    json!({"schema":1,"agent":rows.iter().find(|a|a["id"] == request["agent_id"])?,
                    "prompt":"Track the dropped frame to its caller.","result":null,"steps":[{"name":"Read","target":"src/frames.rs","status":"done"}],"steps_total":1})
                }
                _ => return None,
            };
            Some(json!({"ok":true,"result":result}))
        });
        let mut h = Harness::with_client(repo, out, width, height, None, client);
        h.connect(repo, false);
        Self {
            h,
            rows,
            revision: 0,
        }
    }

    pub fn install(&mut self, rows: Vec<Value>) {
        self.revision += 1;
        let rows: Vec<Agent> = {
            *self.rows.lock().unwrap() = rows.clone();
            rows.into_iter()
                .map(|r| serde_json::from_value(r).unwrap())
                .collect()
        };
        self.h.change_snapshot(|s| {
            s.messages.retain(|m| m.id == "m3");
            s.messages[0].text = "Find the cause of the dropped frames.".into();
            s.live_text.clear();
            s.model = claude_choice();
            s.harness =
                Some(serde_json::from_value(json!({"id":"claude","version":null})).unwrap());
            s.tools = rows
                .iter()
                .filter_map(|a| a.call.as_ref())
                .map(|id| Tool {
                    id: id.clone(),
                    name: "Agent".into(),
                    status: ToolStatus::Running,
                    input: "{}".into(),
                    output: String::new(),
                    after: Some(Some("m3".into())),
                })
                .collect();
            s.agents = rows;
        });
        self.h.update(|p, _, cx| {
            let s = (**p.host.thread.snapshot.as_ref().unwrap()).clone();
            // Each illustrated state starts with a fresh host mirror.
            p.host.reconnect();
            p.host.connection.connected = true;
            p.host.connection.connecting = false;
            p.host.connection.status.as_mut().unwrap().protocol_version = 7;
            p.host.connection.has_thread_agents = true;
            p.host.connection.has_checkout_identity = true;
            p.verify_identity_for_test(fixture_host());
            let counts = ThreadAgents {
                running: s
                    .agents
                    .iter()
                    .filter(|a| a.state.is_running() && a.counts_as_agent())
                    .count() as u64,
                commands: s
                    .agents
                    .iter()
                    .filter(|a| a.state.is_running() && !a.counts_as_agent())
                    .count() as u64,
                revision: self.revision,
            };
            let mut threads = p.host.connection.threads().to_vec();
            let thread = threads.iter_mut().find(|t| t.id == THREAD).unwrap();
            thread.agents = Some(counts);
            thread.title = Some("Trace dropped frames".into());
            thread.harness = Some(HarnessId::Claude);
            p.host.connection.set_threads(threads);
            assert!(
                p.host
                    .apply_snapshot(p.host.connection.epoch, p.host.thread.watch_epoch, s)
            );
            p.inject_harnesses(Some(claude_harnesses("ready", None)));
            p.sync_composer(cx);
            p.refresh_live_list(None);
            p.sync_agent_cards(cx);
            p.rebuild_projects(cx);
        });
    }

    pub fn many(&mut self, n: usize) {
        self.install((0..n).map(agent).collect());
    }
}

pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let mut scene = Scene::new(repo, out, width, height);
    scene.h.cx.update(|cx| cx.set_reduce_motion(true));
    scene.h.capture(&format!("agents-older-host-{suffix}"));
    let mut one = agent(0);
    one["doing"] = json!({"name":"Read","target":"src/frames.rs"});
    scene.install(vec![one.clone()]);
    scene.h.capture(&format!("agents-one-{suffix}"));
    scene.many(3);
    scene.h.capture(&format!("agents-several-{suffix}"));
    let mut nested = agent(1);
    nested["parent"] = json!("agent-0");
    nested["call"] = Value::Null;
    scene.install(vec![one.clone(), nested]);
    capture_both(&mut scene.h, &format!("agents-nested-{suffix}"));
    let mut ended = agent(1);
    ended["state"] = json!("completed");
    ended["elapsed_ms"] = json!(28000);
    for state in ["failed", "unknown"] {
        one["state"] = json!(state);
        scene.install(vec![one.clone(), ended.clone()]);
        scene.h.capture(&format!("agents-{state}-{suffix}"));
    }
    let mut command = agent(3);
    command["kind"] = json!("command");
    command["name"] = Value::Null;
    command["task"] = json!("cargo test --workspace");
    scene.install(vec![command.clone()]);
    scene.h.capture(&format!("agents-command-{suffix}"));
    command["harness"] = json!("codex");
    command["task"] = json!("codex review");
    scene.install(vec![command]);
    scene.h.capture(&format!("agents-harness-{suffix}"));
    let rows: Vec<_> = (4..12).map(agent).collect();
    scene.install(rows);
    scene.h.capture(&format!("agents-card-closed-{suffix}"));
    scene
        .h
        .update(|p, _, cx| p.set_agent_card(THREAD, true, cx));
    scene.h.capture(&format!("agents-card-open-{suffix}"));
    scene
        .h
        .update(|p, window, cx| p.open_agent_menu("turn-agents", "m3", window, cx));
    scene.h.capture(&format!("agents-list-{suffix}"));
    scene.h.keystroke("escape");
    scene
        .h
        .update(|p, _, cx| p.set_agent_card(THREAD, false, cx));
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn agent_controls_open_reported_details_and_keep_their_place() {
    if !isolated("agents::agent_controls_open_reported_details_and_keep_their_place") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    scene.many(8);
    let h = &mut scene.h;
    let button = |h: &mut Harness, name: &str| {
        h.draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.role == Role::Button && n.label.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("missing button {name}"))
            .bounds
    };
    let state = button(h, "8 agents working");
    let count = button(h, "8 agents, show agents");
    cards::click(h, count.center(), MouseButton::Left);
    assert!(
        h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("card-agent"))
    );
    assert_eq!(state, button(h, "8 agents working"));
    cards::click(h, state.center(), MouseButton::Left);
    assert!(
        h.draw_a11y()
            .has_node(Role::Menu, |n| n.label.as_deref() == Some("Agents"))
    );
    h.keystroke("down");
    h.keystroke("enter");
    assert!(!h.draw_a11y().has_node(Role::Menu, |_| true));
    h.update(|p, _, _| {
        assert!(p.workspace.agents.detail_loaded("agent-1"));
        assert!(p.card_is_open(THREAD));
    });
    h.update(|p, _, cx| p.set_agent_card(THREAD, false, cx));
    assert!(
        !h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("card-agent"))
    );
    // A row has a fixed hit target even while its detail is disclosed.
    assert_eq!(
        button(h, "Explore, Trace the redraw path, Running")
            .size
            .height,
        px(26.)
    );
    scene.many(40);
    let h = &mut scene.h;
    h.update(|p, _, _| header::scroll_away(p));
    let header = h
        .draw_a11y()
        .nodes
        .into_iter()
        .find(|n| n.path.contains("header-agents") && n.role == Role::Button)
        .expect("count in the header away from the live end");
    assert_eq!(header.label.as_deref(), Some("40 agents working"));
    cards::click(h, header.bounds.center(), MouseButton::Left);
    assert!(
        h.draw_a11y()
            .has_node(Role::Menu, |n| n.label.as_deref() == Some("Agents"))
    );
    h.keystroke("escape");
    assert!(!h.draw_a11y().has_node(Role::Menu, |_| true));
}
