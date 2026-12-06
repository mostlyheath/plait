//! Step 59 exercises real list and detail reads through an in-process host.
mod panel;
use super::*;
use crate::ui::Workspace;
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
    details: Arc<Mutex<std::collections::HashMap<String, Value>>>,
    revision: u64,
    #[cfg(debug_assertions)]
    list_revision: Arc<std::sync::atomic::AtomicU64>,
    #[cfg(debug_assertions)]
    pages: Arc<Mutex<Vec<Option<String>>>>,
    dropped: Arc<std::sync::atomic::AtomicU64>,
    reads: Arc<std::sync::atomic::AtomicUsize>,
}

impl Scene {
    pub fn new(repo: &Path, out: Option<&Path>, width: f32, height: f32) -> Self {
        let rows = Arc::new(Mutex::new(Vec::<Value>::new()));
        let reported = rows.clone();
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let details = Arc::new(Mutex::new(std::collections::HashMap::<String, Value>::new()));
        let detail_replies = details.clone();
        let requests = reads.clone();
        #[cfg(debug_assertions)]
        let pages = Arc::new(Mutex::new(Vec::new()));
        #[cfg(debug_assertions)]
        let page_requests = pages.clone();
        let dropped = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let dropped_count = dropped.clone();
        let list_revision = Arc::new(std::sync::atomic::AtomicU64::new(100));
        let reply_revision = list_revision.clone();
        let client = test_host::TestHost::read_client_with(std::env::temp_dir(), move |request| {
            if matches!(
                request["op"].as_str(),
                Some("thread_agent" | "thread_agents")
            ) {
                requests.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            let rows = reported.lock().unwrap();
            let result = match request["op"].as_str()? {
                "history" if request["before"].is_null() => json!({"items":[],"before":null}),
                "thread_agents" => {
                    #[cfg(debug_assertions)]
                    if request["run"].is_null() {
                        page_requests
                            .lock()
                            .unwrap()
                            .push(request["before"].as_str().map(str::to_owned));
                    }
                    let end = request["before"]
                        .as_str()
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(rows.len());
                    // Small pages exercise older turns outside the snapshot.
                    let start = if request["run"] == "latest" {
                        0
                    } else {
                        end.saturating_sub(2)
                    };
                    json!({"schema":1,"agents":rows[start..end],"before":(start>0).then(||start.to_string()),"revision":reply_revision.load(std::sync::atomic::Ordering::Relaxed),"dropped":dropped_count.load(std::sync::atomic::Ordering::Relaxed)})
                }
                "thread_agent" => {
                    let agent = rows.iter().find(|a| a["id"] == request["agent_id"])?;
                    let mut reply = json!({"schema":1,"agent":agent,
                    "prompt":"Track the dropped frame to its caller.","result":null,"steps":(0..7).map(|i| json!({"name":"Read","target":(i>0).then_some("src/frames.rs"),"status":"done"})).collect::<Vec<_>>(),"steps_total":7});
                    if let Some(detail) = detail_replies
                        .lock()
                        .unwrap()
                        .get(request["agent_id"].as_str()?)
                    {
                        if detail.get("error").is_some() {
                            return Some(detail.clone());
                        }
                        reply.as_object_mut()?.extend(detail.as_object()?.clone());
                    }
                    reply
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
            details,
            revision: 0,
            #[cfg(debug_assertions)]
            list_revision,
            #[cfg(debug_assertions)]
            pages,
            dropped,
            reads,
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
            p.host.connection.set_thread_agents_capability(true);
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
            thread.agents = (!s.agents.is_empty()).then_some(counts);
            thread.title = Some("Trace dropped frames".into());
            thread.harness = Some(HarnessId::Claude);
            p.host.connection.set_threads(threads);
            assert!(p.host.apply_snapshot(
                p.host.connection.epoch,
                p.host.thread.watch_epoch,
                0,
                s
            ));
            p.inject_harnesses(Some(claude_harnesses("ready", None)));
            p.sync_composer(cx);
            p.refresh_live_list(None);
            p.sync_agent_cards(cx);
            p.rebuild_projects(cx);
        });
    }

    pub fn reads(&self) -> usize {
        self.reads.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn many(&mut self, n: usize) {
        self.install((0..n).map(agent).collect());
    }
}

pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let mut scene = Scene::new(repo, out, width, height);
    scene.h.cx.update(|cx| cx.set_reduce_motion(true));
    #[cfg(debug_assertions)]
    {
        let before = scene.h.draw_a11y();
        before.assert_no_duplicates("older host");
        assert!(!before.nodes.iter().any(|n| {
            [
                "agent-call",
                "card-agent",
                "header-agents",
                "turn-agents",
                "background-agents",
                "agent-count",
                "agent-menu",
            ]
            .iter()
            .any(|id| n.path.contains(id))
        }));
        scene.h.update(|p, _, cx| {
            p.set_agent_card(THREAD, true, cx);
            p.host.connection.set_thread_agents_capability(true);
        });
        assert_eq!(
            before.nodes,
            scene.h.draw_a11y().nodes,
            "same thread with capability and no report"
        );
        scene
            .h
            .update(|p, _, _| p.host.connection.set_thread_agents_capability(false));
    }
    scene.h.capture(&format!("agents-older-host-{suffix}"));
    assert_eq!(scene.reads(), 0);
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
    let mut paused = agent(2);
    paused["state"] = json!("paused");
    one["state"] = json!("failed");
    scene.install(vec![one.clone(), paused, agent(4)]);
    scene
        .h
        .update(|p, _, cx| p.set_agent_card(THREAD, true, cx));
    scene.h.capture(&format!("agents-card-states-{suffix}"));
    scene
        .h
        .update(|p, _, cx| p.set_agent_card(THREAD, false, cx));
    let mut command = agent(3);
    command["kind"] = json!("command");
    command["name"] = Value::Null;
    command["task"] = json!("cargo test --workspace");
    scene.install(vec![command.clone()]);
    scene.h.capture(&format!("agents-command-{suffix}"));
    scene.h.change_snapshot(|s| s.status = ThreadStatus::Idle);
    scene.h.capture(&format!("agents-after-turn-{suffix}"));
    scene
        .h
        .change_snapshot(|s| s.status = ThreadStatus::Running);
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
    panel::walk(repo, out, suffix, width, height);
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
        assert_eq!(p.panel_kind(), Some(plait_client::panel::PanelKind::Agents));
        assert!(p.workspace.agents.detail_loaded("agent-1"));
        assert!(p.card_is_open(THREAD));
    });
    h.update(|p, w, cx| {
        p.show_tab(Workspace::Conversation, w, cx);
        p.set_agent_card(THREAD, false, cx)
    });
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

#[cfg(debug_assertions)]
fn control(h: &mut Harness, part: &str) -> Bounds<Pixels> {
    h.draw_a11y()
        .nodes
        .into_iter()
        .find(|n| n.role == Role::Button && n.path.contains(part))
        .unwrap_or_else(|| panic!("missing {part}"))
        .bounds
}

#[cfg(debug_assertions)]
fn click_control(h: &mut Harness, part: &str) {
    let bounds = control(h, part);
    cards::click(h, bounds.center(), MouseButton::Left);
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn moving_an_orphan_above_the_reader_keeps_the_message_and_pixel_offset() {
    if !isolated("agents::moving_an_orphan_above_the_reader_keeps_the_message_and_pixel_offset") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 900., 600.);
    let mut child = agent(1);
    child["call"] = Value::Null;
    child["parent"] = json!("agent-0");
    scene.install(vec![child]);
    scene.h.change_snapshot(|s| {
        s.tools
            .push(tool("tool-0", "Agent", ToolStatus::Running, "{}", ""));
        s.tools[0].after = Some(Some("m3".into()));
        s.messages.extend((0..40).map(|i| Message {
            id: format!("m-{i}"),
            text: format!("Message {i}"),
            role: MessageRole::Assistant,
            ..Default::default()
        }));
    });
    scene.h.update(|p, _, _| {
        let old = p.workspace.history.display.clone().unwrap();
        let index = p.workspace.live_layout.row_of_message["m-12"];
        assert!(index < p.workspace.live_layout.row_of_agent["agent-1"]);
        p.workspace.live_scroll.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(7.),
        });
        let mut snapshot = (*old).clone();
        snapshot
            .agents
            .push(serde_json::from_value(agent(0)).unwrap());
        assert!(p.host.apply_snapshot(
            p.host.connection.epoch,
            p.host.thread.watch_epoch,
            0,
            snapshot
        ));
        p.refresh_live_list(Some(&old));
        assert!(p.workspace.live_layout.row_of_agent["agent-1"] < index);
        let offset = p.workspace.live_scroll.logical_scroll_top();
        assert_eq!(
            offset.item_ix,
            p.workspace.live_layout.row_of_message["m-12"]
        );
        assert_eq!(offset.offset_in_item, px(7.));
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn another_cards_agent_opens_after_the_journal_switch_and_snapshot() {
    if !isolated("agents::another_cards_agent_opens_after_the_journal_switch_and_snapshot") {
        return;
    }
    use crate::ui::tab_lifecycle::Intent;
    use plait_client::tabs::{
        TabTarget,
        bookmark::{self, BookmarkRecord, ConversationScroll, ThreadBookmark},
    };

    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    scene.many(40);
    let h = &mut scene.h;
    let other = "thr_0c44a9d1";
    let (journal, data) =
        plait_client::session::Journal::open(&dir.path().join("session"), "/fixture-host".into())
            .unwrap();
    let mut bookmark = ThreadBookmark::default();
    bookmark.conversation.before = Some("earlier".into());
    bookmark.conversation.scroll = ConversationScroll::Anchored {
        row: "agent:agent-30".into(),
        offset_millipoints: 0,
    };
    let name = "view-test".to_owned();
    journal
        .write_record_bytes(
            &name,
            &bookmark::encode_extended(&bookmark).unwrap(),
            bookmark::EXTENDED_BOOKMARK_LIMIT,
        )
        .unwrap();
    let stored = BookmarkRecord::stored(bookmark.view, name).unwrap();
    let (first, second, mut snapshot) = h
        .window
        .update(&mut h.cx, |p, _, cx| {
            let first = p.tabs.model.active().unwrap();
            let second = p
                .tabs
                .model
                .open(
                    TabTarget::Existing {
                        id: other.into(),
                        checkout: p.tab_checkout(repo.clone()),
                    },
                    Some(p.host.connection.epoch),
                )
                .unwrap();
            p.tabs.model.activate(first).unwrap();
            p.session.journal = Some(journal);
            p.session.data = Some(data);
            let mut threads = p.host.connection.threads().to_vec();
            threads[1].agents = threads[0].agents;
            p.host.connection.set_threads(threads);
            p.set_agent_card(other, true, cx);
            p.host.connection.connected = false; // Deliver the watch frame below.
            (
                first,
                second,
                p.host.thread.snapshot.as_deref().unwrap().clone(),
            )
        })
        .unwrap();
    snapshot.id = other.into();
    h.settle();

    // A refused switch must not reveal the agent on a later activation.
    h.update(|p, _, _| {
        p.host.creation.creating = true;
        p.host.creation.checkout = repo.join("pending");
    });
    click_control(h, "card-agent");
    h.update(|p, w, cx| {
        assert_eq!(p.tabs.model.active(), Some(first));
        assert!(
            p.notice
                .as_deref()
                .unwrap()
                .contains("pending thread creation")
        );
        p.host.creation.creating = false;
        p.host.creation.checkout = repo.clone();
        p.continue_tab(Intent::Activate(second), w, cx);
    });
    h.update(|p, w, cx| {
        assert_eq!(p.tabs.model.active(), Some(second));
        assert!(p.workspace.agents.reveal.is_none());
        p.request_tab(Intent::Activate(first), w, cx);
    });

    for record in [BookmarkRecord::capture(&bookmark).unwrap(), stored] {
        let stored = matches!(record, BookmarkRecord::Stored { .. });
        h.update(|p, _, _| {
            p.tabs.model.save_bookmark(second, record).unwrap();
        });
        click_control(h, "card-agent");
        h.update(|p, w, cx| {
            assert_eq!(p.host.thread.selected.as_deref(), Some(other));
            assert_eq!(p.workspace.agents.reveal.as_deref(), Some("agent-0"));
            assert!(
                p.workspace
                    .restore
                    .as_ref()
                    .unwrap()
                    .conversation
                    .before
                    .is_none()
            );
            assert!(!p.workspace.restore_pending[0]);
            // The watch is connected when its snapshot arrives.
            p.host.connection.connected = true;
            // Deliver a snapshot while the stored bookmark is still being read.
            if stored {
                p.hydrate_tab(w, cx);
            }
            assert!(p.host.apply_snapshot(
                p.host.connection.epoch,
                p.host.thread.watch_epoch,
                0,
                snapshot.clone()
            ));
            p.refresh_live_list(None);
            if !stored {
                let history = &mut p.workspace.history;
                history.enabled = true;
                Arc::make_mut(&mut history.cache).detached = true;
            }
            p.resume_card_reveal(w, cx);
            if stored {
                assert!(p.tabs.lifecycle.hydrating);
                assert!(p.workspace.agents.reveal.is_some());
            }
            p.conversation_changed(w, cx);
        });
        h.draw_a11y().assert_no_duplicates("revealed agent");
        h.update(|p, w, cx| {
            assert!(
                !p.workspace.history.cache.detached,
                "{:?}",
                p.workspace.history.error
            );
            assert!(p.workspace.agents.detail_loaded("agent-0"));
            assert!(p.workspace.agents.reveal.is_none());
            assert_eq!(
                p.workspace.live_scroll.logical_scroll_top().item_ix,
                p.workspace.live_layout.row_of_agent["agent-0"]
            );
            p.host.connection.connected = false;
            p.request_tab(Intent::Activate(first), w, cx);
        });
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn background_runs_share_one_mark_and_history_does_not_hide_the_live_count() {
    if !isolated("agents::background_runs_share_one_mark_and_history_does_not_hide_the_live_count")
    {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    let mut older = agent(1);
    older["run"] = json!("older");
    older["call"] = Value::Null;
    scene.install(vec![older, agent(0)]);
    scene.h.change_snapshot(|s| {
        s.messages.insert(
            0,
            Message {
                id: "older".into(),
                role: MessageRole::User,
                text: "Earlier request".into(),
                ..Default::default()
            },
        );
        s.agents_truncated = true;
    });
    scene.h.update(|p, _, _| {
        let snapshot = (**p.host.thread.snapshot.as_ref().unwrap()).clone();
        assert!(p.host.apply_snapshot(
            p.host.connection.epoch,
            p.host.thread.watch_epoch,
            0,
            snapshot
        ));
        p.host.apply_history_agents(
            p.host.connection.epoch,
            p.host.thread.watch_epoch,
            THREAD,
            0,
            plait_client::history::PageAgents {
                agents: vec![],
                truncated: true,
                older: true,
            },
        );
        assert_eq!(p.agent_words("m3"), Some("1 agent working"));
        assert!(!p.background_spinner("older"));
        assert!(!p.background_spinner("m3"));
        let mut threads = p.host.connection.threads().to_vec();
        let counts = threads[0].agents.as_mut().unwrap();
        counts.revision += 1;
        counts.running += 1;
        p.host.connection.set_threads(threads);
        assert_eq!(p.agent_words("m3"), Some("agents working"));
    });
    control(&mut scene.h, "background-agents");
    scene.h.change_snapshot(|s| s.status = ThreadStatus::Idle);
    scene.h.update(|p, _, _| {
        assert!(!p.background_spinner("older"));
        assert!(p.background_spinner("m3"));
        p.host.connection.connected = false;
        assert!(!p.background_spinner("m3"));
    });
    let n = scene
        .h
        .draw_a11y()
        .nodes
        .iter()
        .filter(|n| n.role == Role::Button && n.path.contains("background-agents"))
        .count();
    assert_eq!(n, 2);
    let h = &mut scene.h;
    click_control(h, "background-agents");
    assert!(h.draw_a11y().has_node(Role::Menu, |_| true));
    click_control(h, "background-agents");
    assert!(!h.draw_a11y().has_node(Role::Menu, |_| true));
    h.change_snapshot(|s| {
        s.messages.push(Message {
            id: "no-reports".into(),
            role: MessageRole::User,
            text: "Next request".into(),
            ..Default::default()
        })
    });
    header::add_history(h);
    h.update(|p, _, _| {
        p.host.connection.connected = true;
        header::scroll_away(p);
        assert_eq!(p.current_agent_run(), None);
        assert_eq!(p.header_agent_run(), Some("m3"));
    });
    control(h, "header-agents");
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn list_trigger_focus_tab_modals_and_disappearing_header() {
    if !isolated("agents::list_trigger_focus_tab_modals_and_disappearing_header") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    scene.many(2);
    let h = &mut scene.h;
    let is_open = |h: &mut Harness| {
        h.draw_a11y()
            .has_node(Role::Menu, |n| n.label.as_deref() == Some("Agents"))
    };
    click_control(h, "turn-agents");
    assert!(is_open(h));
    click_control(h, "turn-agents");
    assert!(!is_open(h), "second press closes the list");
    click_control(h, "turn-agents");
    assert!(is_open(h));
    h.keystroke("tab");
    assert!(!is_open(h));
    click_control(h, "turn-agents");
    h.update(|p, w, cx| w.focus(&p.focus, cx));
    assert!(!is_open(h));
    click_control(h, "turn-agents");
    h.update(|p, w, cx| p.open_page(Some(SettingsPage::Application), w, cx));
    assert!(!is_open(h));
    h.update(|p, w, cx| p.open_page(None, w, cx));
    click_control(h, "turn-agents");
    h.update(|p, w, cx| p.toggle_command_palette(w, cx));
    assert!(!is_open(h));
    h.update(|p, w, cx| p.close_overlay(true, w, cx));
    scene.many(40);
    let h = &mut scene.h;
    h.update(|p, _, _| header::scroll_away(p));
    click_control(h, "header-agents");
    assert!(is_open(h));
    h.update(|p, _, _| p.workspace.live_scroll.scroll_to_end());
    h.draw();
    h.update(|p, w, _| {
        assert!(p.workspace.agents.menu.is_none(), "the trigger disappeared");
        assert!(p.focus.is_focused(w));
    });
    h.keystroke("escape");
    assert!(!is_open(h));
    h.update(|p, w, _| assert!(p.focus.is_focused(w)));

    // The run can disappear before the list is first painted. Start from a
    // frame with no focus path so GPUI's generic focus-loss handler cannot mask it.
    h.update(|p, _, _| header::scroll_away(p));
    control(h, "header-agents");
    h.cx.update_window(h.window.into(), |root, w, cx| {
        w.blur(cx);
        w.draw(cx).clear(cx);
        root.downcast::<Plait>().unwrap().update(cx, |p, cx| {
            p.open_agent_menu("header-agents", "m3", w, cx);
            p.host.connection.set_thread_agents_capability(false);
            p.rebuild_agent_view();
        });
    })
    .unwrap();
    h.draw();
    h.update(|p, w, _| {
        assert!(p.workspace.agents.menu.is_none(), "menu never mounted");
        assert!(p.focus.is_focused(w));
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn list_preserves_outside_focus_and_passes_modified_tab() {
    if !isolated("agents::list_preserves_outside_focus_and_passes_modified_tab") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    scene.many(1);
    let h = &mut scene.h;
    click_control(h, "turn-agents");
    for key in ["alt-tab", "cmd-tab", "ctrl-tab", "ctrl-shift-tab"] {
        h.keystroke(key);
        assert!(h.draw_a11y().has_node(Role::Menu, |_| true), "{key}");
    }
    let input = h
        .draw_a11y()
        .nodes
        .into_iter()
        .find(|n| n.role == Role::MultilineTextInput)
        .unwrap();
    cards::click(h, input.bounds.center(), MouseButton::Left);
    h.update(|p, w, cx| {
        assert!(p.workspace.agents.menu.is_none());
        assert!(p.visible_composer().unwrap().focus_handle(cx).is_focused(w));
    });

    // A mouse handler may have moved focus before outside dismissal runs.
    click_control(h, "turn-agents");
    h.update(|p, w, cx| {
        p.focus_composer(w, cx);
        p.close_agent_menu(w, cx);
        assert!(p.visible_composer().unwrap().focus_handle(cx).is_focused(w));
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn agent_disclosures_resume_and_expose_reported_steps_and_commands() {
    if !isolated("agents::agent_disclosures_resume_and_expose_reported_steps_and_commands") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    let mut counted = agent(0);
    counted["steps"] = json!(7);
    counted["tokens"] = json!(42);
    scene.install(vec![counted]);
    let h = &mut scene.h;
    h.update(|p, w, cx| {
        let mut shown = p.preferences.value.shown();
        shown.counts_and_hints = true;
        p.preferences.value.set_shown(shown);
        p.reveal_agent("agent-0", cx);
        p.present_workspace(crate::ui::Workspace::Files, w, cx);
        p.present_workspace(crate::ui::Workspace::Conversation, w, cx);
    });
    h.update(|p, _, _| assert!(p.workspace.agents.detail_loaded("agent-0")));
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("agent detail");
    assert!(frame.has_node(Role::List, |n| n.label.as_deref() == Some("Steps")));
    assert!(frame.has_node(Role::Button, |n| {
        n.label
            .as_deref()
            .is_some_and(|s| s.contains("7 steps, 42 tokens"))
    }));
    assert_eq!(
        frame
            .nodes
            .iter()
            .filter(|n| n.role == Role::ListItem && n.path.contains("agent-step"))
            .count(),
        5
    );
    click_control(h, "agent-steps");
    assert!(
        h.draw_a11y()
            .has_node(Role::ListItem, |n| n.label.as_deref() == Some("Read, Done"))
    );
    let mut command = agent(2);
    command["kind"] = json!("command");
    command["task"] = json!("cargo test");
    scene.install(vec![command]);
    click_control(&mut scene.h, "agent-call");
    assert!(
        scene
            .h
            .draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("agent-detail")
                && n.label.as_deref().or(n.value.as_deref()) == Some("cargo test"))
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn card_arrows_restore_focus_and_expanded_work_uses_the_column() {
    if !isolated("agents::card_arrows_restore_focus_and_expanded_work_uses_the_column") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    let mut rows = (0..8).map(agent).collect::<Vec<_>>();
    rows[0]["state"] = json!("failed");
    scene.install(rows);
    let h = &mut scene.h;
    click_control(h, "agent-count");
    h.keystroke("tab");
    h.keystroke("left");
    h.update(|p, _, _| assert!(!p.card_is_open(THREAD)));
    h.keystroke("right");
    h.update(|p, _, _| assert!(p.card_is_open(THREAD)));
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("open card");
    assert!(frame.has_node(Role::TreeItem, |n| {
        n.label.as_deref().is_some_and(|s| s.contains("7 agents"))
    }));
    assert!(
        frame
            .nodes
            .iter()
            .any(|n| n.label.as_deref().or(n.value.as_deref()) == Some("2 more"))
    );
    click_control(h, "agent-work");
    let rows = h
        .draw_a11y()
        .nodes
        .into_iter()
        .filter(|n| n.path.contains("agent-call") && n.role == Role::Button)
        .collect::<Vec<_>>();
    assert!(rows.len() > 1);
    assert_eq!(rows[0].bounds.size.width, rows[1].bounds.size.width);
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn first_report_preserves_state_line_alignment_in_both_turn_styles() {
    if !isolated("agents::first_report_preserves_state_line_alignment_in_both_turn_styles") {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    let group = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.role == Role::Group && n.path.contains("turn-state"))
            .unwrap()
            .bounds
    };
    for style in [
        plait_client::preferences::Turns::Line,
        plait_client::preferences::Turns::Bubbles,
    ] {
        scene.many(0);
        let h = &mut scene.h;
        h.update(|p, _, _| p.preferences.value.turns = style);
        h.change_snapshot(|s| {
            let mut t = tool("tool-0", "Agent", ToolStatus::Running, "{}", "");
            t.after = Some(Some("m3".into()));
            s.tools.push(t);
        });
        let before = group(h);
        scene.many(1);
        let h = &mut scene.h;
        assert_eq!(before, group(h));
        let label = control(h, "turn-agents");
        let inset = if style == plait_client::preferences::Turns::Bubbles {
            19.
        } else {
            0.
        };
        assert_eq!(label.origin.x, before.origin.x + px(inset));
    }
    let mut ended = agent(0);
    ended["state"] = json!("completed");
    scene.install(vec![ended]);
    scene.h.change_snapshot(|s| s.status = ThreadStatus::Idle);
    assert!(
        scene
            .h
            .draw_a11y()
            .has_node(Role::Button, |n| n.label.as_deref()
                == Some("Finished, show agents"))
    );
}
