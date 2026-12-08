//! The panel has an older turn that only the paged host list can supply.
use super::*;

pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let mut scene = Scene::new(repo, out, width, height);
    scene.h.cx.update(|cx| cx.set_reduce_motion(true));
    scene.many(0);
    scene
        .h
        .update(|p, w, cx| p.show_tab(Workspace::Files, w, cx));
    #[cfg(debug_assertions)]
    {
        assert!(
            !scene
                .h
                .draw_a11y()
                .has_node(Role::Tab, |n| n.label.as_deref() == Some("Agents"))
        );
        scene.h.update(|p, w, cx| {
            assert!(
                !p.command_items(w, cx)
                    .iter()
                    .any(|i| i.title == "Show Agents")
            )
        });
    }
    capture_both(&mut scene.h, &format!("agents-panel-none-{suffix}"));
    let mut failed = agent(1);
    failed["state"] = json!("failed");
    failed["note"] = json!("The frame trace could not be opened.");
    failed["parent"] = json!("agent-0");
    failed["call"] = Value::Null;
    let mut command = agent(2);
    command["kind"] = json!("command");
    command["name"] = Value::Null;
    command["task"] = json!("cargo test --workspace");
    let mut running = agent(0);
    running["doing"] = json!({"name":"Read","target":"src/frames.rs"});
    scene.install(vec![running, failed, command]);
    let mut older = agent(3);
    older["run"] = json!("previous");
    older["state"] = json!("completed");
    older["elapsed_ms"] = json!(28000);
    scene.rows.lock().unwrap().insert(0, older);
    scene.details.lock().unwrap().extend([
        ("agent-0".into(), json!({"steps":[
            {"name":"Search","target":"frame_time","status":"done"},
            {"name":"Read","target":"src/render.rs","status":"running"},
            {"name":"Read","target":"src/frames.rs","status":"running"}
        ],"steps_total":3})),
        ("agent-1".into(), json!({"prompt":"Trace the redraw path in the saved frame trace.",
            "steps":[{"name":"Read","target":"frame.trace","status":"error"}],"steps_total":1})),
        ("agent-2".into(), json!({"prompt":null,"result":null,"steps":[],"steps_total":null})),
        ("agent-3".into(), json!({"prompt":"Check the timing tests.","result":"The timing tests passed.","steps":[],"steps_total":null})),
    ]);
    for (id, name) in [
        ("agent-0", "running"),
        ("agent-1", "failed"),
        ("agent-2", "command"),
    ] {
        scene.h.update(|p, w, cx| p.open_agents(Some(id), w, cx));
        capture_both(&mut scene.h, &format!("agents-panel-{name}-{suffix}"));
    }
    #[cfg(debug_assertions)]
    {
        scene.h.update(|p, w, cx| {
            assert!(
                p.command_items(w, cx)
                    .iter()
                    .any(|i| i.title == "Show Agents")
            )
        });
        scene.h.keystroke("down");
        let frame = scene.h.draw_a11y();
        assert!(
            frame
                .nodes
                .iter()
                .any(|n| n.path.contains("panel-agent-detail")
                    && n.label.as_deref().or(n.value.as_deref())
                        == Some("The timing tests passed."))
        );
        assert!(frame.has_node(Role::Tab, |n| n.label.as_deref() == Some("Agents")));
        assert!(frame.has_node(Role::Group, |n| n.label.as_deref() == Some("Agent detail")));
        let labels: Vec<_> = frame
            .nodes
            .iter()
            .filter(|n| n.role == Role::ListBoxOption && n.path.contains("panel-agent-row"))
            .map(|n| n.label.as_deref().unwrap())
            .collect();
        assert_eq!(labels.len(), 4);
        assert!(labels[0].contains("Find where frames are dropped"));
        assert!(labels[1].contains("Trace the redraw path"));
        assert!(labels[3].contains("Read the timing tests"));

        scene.h.update(|p, w, cx| p.toggle_command_palette(w, cx));
        assert!(shown(&mut scene.h).iter().any(|name| name == "Show Agents"));
        scene
            .h
            .update(|p, _, _| p.host.connection.set_thread_agents_capability(false));
        assert!(!shown(&mut scene.h).iter().any(|name| name == "Show Agents"));
        scene.h.keystroke("escape");
        scene
            .h
            .update(|p, w, cx| assert!(p.focus.contains_focused(w, cx)));
    }
    if height == 600. {
        // Exercise the per-run recording cap and a detail taller than the window.
        scene.dropped.store(2, std::sync::atomic::Ordering::Relaxed);
        let rows = (0..64)
            .map(|i| {
                let mut row = agent(i);
                if i > 0 {
                    row["state"] = json!("completed");
                }
                row
            })
            .collect();
        scene.details.lock().unwrap().insert("agent-0".into(), json!({
            "steps":(0..20).map(|i| json!({"name":"Read","target":format!("src/render/frame_{i}.rs"),"status":if i==19 {"running"} else {"done"}})).collect::<Vec<_>>(),
            "steps_total":20
        }));
        scene.install(rows);
        scene
            .h
            .update(|p, w, cx| p.open_agents(Some("agent-0"), w, cx));
        capture_both(&mut scene.h, "agents-panel-overflow-narrow");
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn panel_rows_keep_their_place_through_detail_loading_and_idle_frames() {
    if !isolated(
        "agents::panel::panel_rows_keep_their_place_through_detail_loading_and_idle_frames",
    ) {
        return;
    }
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 600.);
    scene.many(10);
    scene.details.lock().unwrap().insert("agent-1".into(), json!({
        "prompt": "Long prompt ".repeat(340), "result": "Long result ".repeat(340),
        "steps": (0..20).map(|_| json!({"name":"Read", "target":"x".repeat(200), "status":"done"})).collect::<Vec<_>>(),
        "steps_total":20
    }));
    scene
        .h
        .update(|p, _, _| p.preferences.value.panel_width = Some(360));
    let h = &mut scene.h;
    let rows = |frame: crate::ui::a11y::A11yFrame| {
        let list = frame
            .nodes
            .iter()
            .find(|n| n.role == Role::ListBox && n.path.contains("panel-agent-list"))
            .unwrap();
        let options: Vec<_> = frame
            .nodes
            .iter()
            .filter(|n| n.role == Role::ListBoxOption)
            .map(|n| n.bounds)
            .collect();
        (list.bounds, options)
    };
    // Draw before the background executor can deliver the detail.
    let pending =
        h.cx.update_window(h.window.into(), |root, w, cx| {
            root.downcast::<Plait>()
                .unwrap()
                .update(cx, |p, cx| p.open_agents(Some("agent-1"), w, cx));
            crate::ui::a11y::collect(|| w.draw(cx).clear(cx)).1
        })
        .unwrap();
    assert!(
        pending
            .nodes
            .iter()
            .any(|n| n.path.contains("panel-agent-detail")
                && n.label.as_deref().or(n.value.as_deref()) == Some("Loading…"))
    );
    let bounds = rows(pending);
    assert!(bounds.0.size.height > px(200.));
    assert!(bounds.1.len() >= 8);
    h.settle();
    let ready = h.draw_a11y();
    assert!(ready.has_node(Role::List, |n| n.label.as_deref() == Some("Steps")));
    let list = bounds.0;
    assert!(list.size.width < px(360.));
    for step in ready
        .nodes
        .iter()
        .filter(|n| n.role == Role::ListItem && n.path.contains("panel-agent-detail"))
    {
        assert!(
            step.bounds.right() <= list.right(),
            "step exceeds panel: {:?}",
            step.bounds
        );
    }
    let last_step = ready
        .nodes
        .iter()
        .rfind(|n| n.role == Role::ListItem && n.path.contains("panel-agent-detail"))
        .unwrap();
    assert!(last_step.bounds.bottom() > px(600.));
    let last_y = last_step.bounds.top();
    assert_eq!(rows(ready), bounds);
    h.wheel(point(list.center().x, list.bottom() + px(35.)), -300.);
    let scrolled = h.draw_a11y();
    assert!(
        scrolled
            .nodes
            .iter()
            .rfind(|n| n.role == Role::ListItem && n.path.contains("panel-agent-detail"))
            .unwrap()
            .bounds
            .top()
            < last_y
    );
    h.update(|p, w, cx| p.open_agents(Some("agent-0"), w, cx));
    assert_eq!(rows(h.draw_a11y()), bounds);
    let reads = scene.reads();
    scene.h.cx.advance_clock(Duration::from_secs(10));
    assert_eq!(rows(scene.h.draw_a11y()), bounds);
    assert_eq!(scene.reads(), reads);
}

#[cfg(debug_assertions)]
fn selected(h: &mut Harness) -> Option<String> {
    h.draw_a11y()
        .nodes
        .into_iter()
        .find(|n| n.role == Role::ListBoxOption && n.selected == Some(true))
        .and_then(|n| n.label)
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn panel_list_owns_one_tab_stop_and_its_offscreen_selection() {
    if !isolated("agents::panel::panel_list_owns_one_tab_stop_and_its_offscreen_selection") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 900., 600.);
    scene.many(30);
    let h = &mut scene.h;
    h.update(|p, w, cx| p.open_agents(None, w, cx));
    h.update(|p, w, _| assert!(p.panel_fills() && p.agent_list_focus.is_focused(w)));
    let first = selected(h).unwrap();
    h.keystroke("up");
    assert_eq!(selected(h).as_ref(), Some(&first));
    h.keystroke("down");
    let second = selected(h).unwrap();
    assert_ne!(first, second);
    h.update(|p, w, _| assert!(p.agent_list_focus.is_focused(w)));
    let bounds = h
        .draw_a11y()
        .nodes
        .into_iter()
        .find(|n| n.role == Role::ListBox)
        .unwrap()
        .bounds;
    h.wheel(bounds.center(), -1000.);
    let offscreen = h.draw_a11y();
    offscreen.assert_no_duplicates("scrolled list");
    assert!(
        offscreen.has_node(Role::ListBoxOption, |n| n.selected == Some(true)
            && n.label.as_ref() == Some(&second)
            && !n.supports_focus
            && n.bounds.size.height == px(0.))
    );
    h.keystroke("shift-tab");
    h.update(|p, w, cx| {
        assert!(!p.agent_list_focus.is_focused(w));
        assert!(p.panel_focus[p.panel_focus_kind() as usize].contains_focused(w, cx));
    });
    assert!(
        h.draw_a11y()
            .has_node(Role::ListBoxOption, |n| n.bounds.size.height == px(0.)
                && n.selected == Some(true)
                && n.supports_focus)
    );
    h.keystroke("down");
    assert_eq!(selected(h), Some(second));
    h.keystroke("tab");
    h.update(|p, w, _| assert!(p.agent_list_focus.is_focused(w)));
    h.keystroke("up");
    assert_eq!(selected(h), Some(first));
    h.keystroke("tab");
    h.update(|p, w, cx| {
        assert!(!p.panel_focus[p.panel_focus_kind() as usize].contains_focused(w, cx))
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn panel_pages_only_when_visible_and_recovers_truncated_updates() {
    if !isolated("agents::panel::panel_pages_only_when_visible_and_recovers_truncated_updates") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(5);
    scene.dropped.store(3, std::sync::atomic::Ordering::Relaxed);
    let h = &mut scene.h;
    // A draw can see an updated model before its observer runs. It must
    // neither open a disclosure nor dispatch a list request on its own.
    h.cx.update_window(h.window.into(), |root, w, cx| {
        let root = root.downcast::<Plait>().unwrap();
        root.update(cx, |p, _| {
            p.tabs
                .model
                .panel_mut()
                .unwrap()
                .open_on(plait_client::panel::PanelKind::Agents)
        });
        w.refresh();
        let frame = crate::ui::a11y::collect(|| w.draw(cx).clear(cx)).1;
        assert!(!frame.has_node(Role::Group, |n| n.label.as_deref() == Some("Agent detail")));
        root.update(cx, |p, _| p.tabs.model.panel_mut().unwrap().close());
    })
    .unwrap();
    h.settle();
    h.update(|p, w, cx| {
        p.open_agents(None, w, cx);
        p.toggle_overview(w, cx);
    });
    h.draw();
    assert!(scene.pages.lock().unwrap().is_empty());
    assert_eq!(scene.reads(), 0);
    scene.h.update(|p, w, cx| {
        p.close_overview(w, cx);
        p.sync_agents_panel(w, cx);
        // Initial pagination agrees with the catalog.
        let mut threads = p.host.connection.threads().to_vec();
        threads[0].agents.as_mut().unwrap().revision = 100;
        p.host.connection.set_threads(threads);
    });
    assert_eq!(
        *scene.pages.lock().unwrap(),
        [None, Some("3".into()), Some("1".into())]
    );
    let frame = scene.h.draw_a11y();
    assert!(
        frame
            .nodes
            .iter()
            .any(|n| n.path.contains("agent-list-dropped")
                && n.label.as_deref().or(n.value.as_deref()) == Some("3 more"))
    );
    scene
        .list_revision
        .store(102, std::sync::atomic::Ordering::Relaxed);
    scene.h.update(|p, _, _| {
        let mut threads = p.host.connection.threads().to_vec();
        threads[0].agents.as_mut().unwrap().revision = 102;
        p.host.connection.set_threads(threads);
    });
    assert_eq!(scene.pages.lock().unwrap().len(), 3);
    scene
        .h
        .update(|p, w, cx| p.show_tab(Workspace::Conversation, w, cx));
    let mut missed = agent(5);
    missed["state"] = json!("completed");
    scene.rows.lock().unwrap().push(missed);
    scene.h.update(|p, _, _| {
        let mut s = (**p.host.thread.snapshot.as_ref().unwrap()).clone();
        s.agents_truncated = true;
        let epoch = p.host.connection.epoch;
        let watch = p.host.thread.watch_epoch;
        assert!(p.host.apply_snapshot(epoch, watch, 0, s.clone()));
        s.agents_truncated = false;
        assert!(p.host.apply_snapshot(epoch, watch, 0, s));
    });
    assert_eq!(scene.pages.lock().unwrap().len(), 3);
    scene.h.update(|p, w, cx| p.open_agents(None, w, cx));
    assert_eq!(
        *scene.pages.lock().unwrap(),
        [None, Some("3".into()), Some("1".into()), None]
    );

    scene.h.update(|p, _, _| {
        assert!(
            p.host
                .connection
                .agents(THREAD)
                .unwrap()
                .get("agent-5")
                .is_some()
        )
    });

    // An older history read and a transient count deficit are independent
    // signals. Both survive a subsequent complete frame before panel sync.
    for revision in [103, 105] {
        let previous = scene.pages.lock().unwrap().len();
        scene
            .list_revision
            .store(revision, std::sync::atomic::Ordering::Relaxed);
        scene.h.update(|p, _, _| {
            let mut threads = p.host.connection.threads().to_vec();
            if revision == 103 {
                for truncated in [true, false] {
                    p.host.apply_history_agents(
                        p.host.connection.epoch,
                        p.host.thread.watch_epoch,
                        THREAD,
                        0,
                        plait_client::history::PageAgents {
                            agents: vec![],
                            truncated,
                            older: true,
                        },
                    );
                }
            } else {
                let summary = threads[0].agents.as_mut().unwrap();
                summary.commands = 1;
                summary.revision = revision - 1;
                p.host.connection.set_threads(threads.clone());
                threads[0].agents.as_mut().unwrap().commands = 0;
            }
            threads[0].agents.as_mut().unwrap().revision = revision;
            p.host.connection.set_threads(threads);
        });
        assert_eq!(scene.pages.lock().unwrap().len(), previous + 1);
    }

    // The 65th agent is counted but has no row and does not truncate the snapshot.
    scene.many(64);
    let previous = scene.pages.lock().unwrap().len();
    scene.dropped.store(4, std::sync::atomic::Ordering::Relaxed);
    scene
        .list_revision
        .store(106, std::sync::atomic::Ordering::Relaxed);
    scene.h.update(|p, _, _| {
        let mut threads = p.host.connection.threads().to_vec();
        threads[0].agents.as_mut().unwrap().revision = 106;
        p.host.connection.set_threads(threads);
    });
    assert_eq!(scene.pages.lock().unwrap().len(), previous + 1);
    assert!(
        scene
            .h
            .draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("agent-list-dropped")
                && n.label.as_deref().or(n.value.as_deref()) == Some("4 more"))
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn reconnect_waits_for_a_fresh_catalog_and_selects_from_a_summary_only() {
    if !isolated(
        "agents::panel::reconnect_waits_for_a_fresh_catalog_and_selects_from_a_summary_only",
    ) {
        return;
    }
    use plait_client::panel::PanelKind;
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(2);
    let h = &mut scene.h;
    h.update(|p, w, cx| p.open_agents(Some("agent-1"), w, cx));
    let mut threads = Vec::new();
    let mut empty_snapshot = None;
    h.update(|p, w, cx| {
        empty_snapshot = p.host.thread.snapshot.as_deref().cloned();
        threads = p.host.connection.threads().to_vec();
        p.workspace.reset_for_reconnect();
        p.host.reconnect();
        p.sync_agents_panel(w, cx);
        assert_eq!(p.panel_kind(), Some(PanelKind::Agents));
        p.host.connection.connecting = false;
        p.host.connection.connected = true;
        p.host.connection.set_thread_agents_capability(true);
    });
    h.window
        .update(&mut h.cx, |p, w, cx| {
            assert_eq!(p.panel_kind(), Some(PanelKind::Agents));
            p.preferences.loaded = false;
            p.initial_thread_list(threads.clone(), w, cx);
            assert!(p.host.connection.agents(THREAD).unwrap().is_empty());
        })
        .unwrap();
    h.settle();
    assert!(
        selected(h)
            .unwrap()
            .contains("Find where frames are dropped")
    );
    h.update(|p, w, cx| {
        p.workspace.reset_for_reconnect();
        p.host.reconnect();
        p.host.connection.connecting = false;
        p.host.connection.connected = true;
        p.host.connection.set_thread_agents_capability(true);
        let mut snapshot = empty_snapshot.take().unwrap();
        snapshot.agents.clear();
        assert!(p.host.apply_snapshot(
            p.host.connection.epoch,
            p.host.thread.watch_epoch,
            0,
            snapshot
        ));
        p.tabs
            .model
            .panel_mut()
            .unwrap()
            .select_scope(plait_client::panel::Scope::Uncommitted);
        p.workspace.panel_change_total = Some("previous counts".into());
        p.watch_all_threads(w, cx);
    });
    h.update(|p, _, _| {
        assert!(p.navigation.error.is_some());
        assert_eq!(p.panel_kind(), Some(PanelKind::Changes));
        assert_ne!(
            p.workspace.panel_change_total.as_deref(),
            Some("previous counts")
        );
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn selected_agent_ends_and_shares_its_detail_with_the_conversation() {
    if !isolated("agents::panel::selected_agent_ends_and_shares_its_detail_with_the_conversation") {
        return;
    }
    use crate::ui::agents::panel::RunningMark;
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    let mut command = agent(1);
    command["kind"] = json!("command");
    scene.install(vec![agent(0), command, agent(2)]);
    scene.details.lock().unwrap().insert(
        "agent-1".into(),
        json!({"prompt":null,"result":null,"steps":[],"steps_total":null}),
    );
    scene.details.lock().unwrap().insert("agent-0".into(), json!({
        "steps":[{"name":"Read","target":"one","status":"running"},{"name":"Read","target":"two","status":"running"}],"steps_total":2
    }));
    let h = &mut scene.h;
    h.update(|p, _, cx| p.toggle_agent_detail("agent-0", cx));
    h.update(|p, w, cx| p.open_agents(Some("agent-0"), w, cx));
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("same disclosure and panel detail");
    assert_eq!(
        frame
            .nodes
            .iter()
            .filter(|n| n.role == Role::Group && n.label.as_deref() == Some("Agent detail"))
            .count(),
        2
    );
    h.update(|p, _, _| {
        assert_eq!(p.panel_running_mark(), Some(RunningMark::Step(1)));
        p.host.connection.connected = false;
        assert_eq!(p.panel_running_mark(), None);
        p.host.connection.connected = true;
    });
    h.update(|p, _, cx| {
        let mut s = (**p.host.thread.snapshot.as_ref().unwrap()).clone();
        s.agents[0].state = plait_client::host::agents::AgentState::Completed;
        assert!(
            p.host
                .apply_snapshot(p.host.connection.epoch, p.host.thread.watch_epoch, 0, s)
        );
        p.refresh_agent_details(cx);
        p.rebuild_agent_view();
    });
    h.update(|p, _, _| assert_eq!(p.panel_running_mark(), None));
    assert!(
        selected(h)
            .unwrap()
            .contains("Find where frames are dropped")
    );
    for id in ["agent-1", "agent-2"] {
        h.update(|p, w, cx| p.open_agents(Some(id), w, cx));
        h.update(|p, _, _| assert_eq!(p.panel_running_mark(), Some(RunningMark::Heading)));
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn disappearing_selection_moves_to_the_first_row_or_none() {
    if !isolated("agents::panel::disappearing_selection_moves_to_the_first_row_or_none") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(3);
    scene
        .h
        .update(|p, w, cx| p.open_agents(Some("agent-2"), w, cx));
    scene.install(vec![agent(1), agent(0)]);
    assert!(
        selected(&mut scene.h)
            .unwrap()
            .contains("Trace the redraw path")
    );
    scene.many(0);
    assert_eq!(selected(&mut scene.h), None);
    assert!(
        !scene
            .h
            .draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("panel-agent-detail"))
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn switching_threads_leaves_the_agents_panel_with_its_thread() {
    if !isolated("agents::panel::switching_threads_leaves_the_agents_panel_with_its_thread") {
        return;
    }
    use crate::ui::tab_lifecycle::Intent;
    use plait_client::{panel::PanelKind, tabs::TabTarget};
    let dir = plait_test_support::directory();
    let repo = fixture_repository(dir.path());
    let mut scene = Scene::new(&repo, None, 1380., 860.);
    scene.many(3);
    scene.h.update(|p, w, cx| p.open_agents(None, w, cx));
    let pages = scene.pages.lock().unwrap().len();
    scene.h.update(|p, w, cx| {
        let first = p.tabs.model.active().unwrap();
        let second = p
            .tabs
            .model
            .open(
                TabTarget::Existing {
                    id: "thr_0c44a9d1".into(),
                    checkout: p.tab_checkout(repo.clone()),
                },
                Some(p.host.connection.epoch),
            )
            .unwrap();
        p.tabs.model.activate(first).unwrap();
        p.host.connection.connected = false;
        p.continue_tab(Intent::Activate(second), w, cx);
        assert_eq!(p.tabs.model.active(), Some(second));
        assert_ne!(p.panel_kind(), Some(PanelKind::Agents));
    });
    assert_eq!(selected(&mut scene.h), None);
    assert_eq!(scene.pages.lock().unwrap().len(), pages);
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn reselecting_and_redisclosing_retry_only_recoverable_detail_errors() {
    if !isolated("agents::panel::reselecting_and_redisclosing_retry_only_recoverable_detail_errors")
    {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(2);
    for (i, code) in ["busy", "not_found"].into_iter().enumerate() {
        scene.details.lock().unwrap().insert(
            format!("agent-{i}"),
            json!({"ok":false,"error":{"code":code,"message":"Read refused"}}),
        );
    }
    scene
        .h
        .update(|p, _, cx| p.toggle_agent_detail("agent-0", cx));
    scene
        .h
        .update(|p, w, cx| p.open_agents(Some("agent-0"), w, cx));
    // One list, one failed disclosure read, and a retry from the panel.
    assert_eq!(scene.reads(), 3);
    scene
        .h
        .update(|p, _, cx| p.toggle_agent_detail("agent-0", cx));
    scene.details.lock().unwrap().remove("agent-0");
    scene
        .h
        .update(|p, _, cx| p.toggle_agent_detail("agent-0", cx));
    assert_eq!(scene.reads(), 4);
    scene
        .h
        .update(|p, _, _| assert!(p.workspace.agents.detail_loaded("agent-0")));
    scene
        .h
        .update(|p, w, cx| p.open_agents(Some("agent-1"), w, cx));
    assert_eq!(scene.reads(), 5);
    for id in ["agent-0", "agent-1"] {
        scene.h.update(|p, w, cx| p.open_agents(Some(id), w, cx));
    }
    scene
        .h
        .update(|p, _, cx| p.toggle_agent_detail("agent-1", cx));
    assert_eq!(scene.reads(), 5);
    assert!(
        scene
            .h
            .draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("panel-agent-detail")
                && n.label.as_deref().or(n.value.as_deref()) == Some("not_found: Read refused"))
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn offline_agents_select_and_show_cached_detail_without_reads() {
    if !isolated("agents::panel::offline_agents_select_and_show_cached_detail_without_reads") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(2);
    scene
        .h
        .update(|p, _, cx| p.toggle_agent_detail("agent-0", cx));
    let reads = scene.reads();
    scene.h.update(|p, w, cx| {
        p.host.connection.connected = false;
        p.open_agents(None, w, cx);
    });
    assert!(
        selected(&mut scene.h)
            .unwrap()
            .contains("Find where frames are dropped")
    );
    assert!(
        scene
            .h
            .draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("panel-agent-detail")
                && n.label.as_deref().or(n.value.as_deref())
                    == Some("Track the dropped frame to its caller."))
    );
    scene.h.keystroke("down");
    assert!(
        selected(&mut scene.h)
            .unwrap()
            .contains("Trace the redraw path")
    );
    assert_eq!(scene.reads(), reads);
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn pane_commands_focus_the_agent_list_for_arrow_navigation() {
    if !isolated("agents::panel::pane_commands_focus_the_agent_list_for_arrow_navigation") {
        return;
    }
    use crate::ui::{FillPanel, FocusNextPane, FocusPreviousPane};
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(2);
    let h = &mut scene.h;
    h.update(|p, w, cx| p.open_agents(None, w, cx));
    for action in [
        Box::new(FocusNextPane) as Box<dyn Action>,
        Box::new(FocusPreviousPane),
        Box::new(FillPanel),
    ] {
        h.update(|p, w, cx| w.focus(&p.focus, cx));
        h.draw();
        h.update(|_, w, cx| w.dispatch_action(action, cx));
        h.update(|p, w, _| assert!(p.agent_list_focus.is_focused(w)));
        h.keystroke("down");
        assert!(selected(h).unwrap().contains("Trace the redraw path"));
        h.keystroke("up");
    }
    // The test platform does not dispatch AccessKit actions. Invoke the same
    // focus listener that each list option registers with GPUI.
    h.update(|p, w, cx| {
        w.focus(&p.focus, cx);
        p.agent_option_focus()(None, w, cx);
        assert!(p.agent_list_focus.is_focused(w));
    });
    h.keystroke("down");
    assert!(selected(h).unwrap().contains("Trace the redraw path"));
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn an_empty_agents_panel_has_no_list_or_list_tab_stop() {
    if !isolated("agents::panel::an_empty_agents_panel_has_no_list_or_list_tab_stop") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 900., 600.);
    scene.many(0);
    scene.h.update(|p, w, cx| {
        let mut threads = p.host.connection.threads().to_vec();
        threads[0].agents = Some(ThreadAgents {
            running: 0,
            commands: 0,
            revision: 100,
        });
        p.host.connection.set_threads(threads);
        p.open_agents(None, w, cx);
    });
    let frame = scene.h.draw_a11y();
    assert!(
        frame
            .nodes
            .iter()
            .any(|n| n.path.contains("agent-list-status")
                && n.label.as_deref().or(n.value.as_deref())
                    == Some("No agent details were recorded."))
    );
    assert!(
        !frame
            .nodes
            .iter()
            .any(|n| n.path.contains("panel-agent-list"))
    );
    scene.h.keystroke("tab");
    scene
        .h
        .update(|p, w, _| assert!(!p.agent_list_focus.is_focused(w)));
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn refresh_pages_back_to_the_previous_list_head() {
    if !isolated("agents::panel::refresh_pages_back_to_the_previous_list_head") {
        return;
    }
    let dir = plait_test_support::directory();
    let mut scene = Scene::new(&fixture_repository(dir.path()), None, 1380., 860.);
    scene.many(6);
    scene.h.update(|p, w, cx| p.open_agents(None, w, cx));
    scene.pages.lock().unwrap().clear();
    scene.rows.lock().unwrap().extend((6..11).map(agent));
    scene
        .list_revision
        .store(101, std::sync::atomic::Ordering::Relaxed);
    scene.h.update(|p, _, _| {
        let mut snapshot = (**p.host.thread.snapshot.as_ref().unwrap()).clone();
        snapshot.agents = vec![serde_json::from_value(agent(10)).unwrap()];
        snapshot.agents_truncated = true;
        assert!(p.host.apply_snapshot(
            p.host.connection.epoch,
            p.host.thread.watch_epoch,
            0,
            snapshot
        ));
        let mut threads = p.host.connection.threads().to_vec();
        threads[0].agents = Some(ThreadAgents {
            running: 11,
            commands: 0,
            revision: 101,
        });
        p.host.connection.set_threads(threads);
    });
    assert_eq!(
        *scene.pages.lock().unwrap(),
        [None, Some("9".into()), Some("7".into())]
    );
    scene.h.update(|p, _, _| {
        let store = p.host.connection.agents(THREAD).unwrap();
        assert_eq!(store.len(), 11);
        for (i, row) in store.agents().iter().enumerate() {
            assert_eq!(row.id, format!("agent-{i}"));
        }
    });
}
