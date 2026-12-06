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
    let mut scene = Scene::new(&repo, None, 900., 600.);
    scene.many(2);
    let h = &mut scene.h;
    let rows = |frame: crate::ui::a11y::A11yFrame| {
        frame
            .nodes
            .into_iter()
            .filter(|n| n.role == Role::ListBoxOption)
            .map(|n| (n.label, n.bounds))
            .collect::<Vec<_>>()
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
    assert_eq!(bounds.len(), 2);
    h.settle();
    let ready = h.draw_a11y();
    assert!(ready.has_node(Role::List, |n| n.label.as_deref() == Some("Steps")));
    assert_eq!(rows(ready), bounds);
    let reads = scene.reads();
    scene.h.cx.advance_clock(Duration::from_secs(10));
    assert_eq!(rows(scene.h.draw_a11y()), bounds);
    assert_eq!(scene.reads(), reads);
}
