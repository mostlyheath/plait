//! The window names its machine in the header and the message box.
use super::*;
use plait_client::preferences::ThreadTabs;

const LONG_MODEL: &str = "forecast-observation-reasoning-large-preview-2026";

fn machine_nodes(h: &mut Harness) -> (Option<String>, Option<String>) {
    let frame = h.draw_a11y();
    let label = |id: &str| {
        frame
            .nodes
            .iter()
            .find(|n| n.path.contains(id))
            .and_then(|n| n.label.clone().or_else(|| n.value.clone()))
    };
    (label("checkout-machine"), label("message-box-machine"))
}

fn this_mac(h: &mut Harness) {
    h.update(|p, _, _| {
        p.host_local = true;
        p.host_workspace.source = super::super::host_workspace::Source::Host(
            plait_client::host::workspace::HostIdentity {
                id: "scene-host".into(),
                name: "workstation".into(),
                platform: "darwin".into(),
            },
        );
        p.state.projects[0].machines[0].name = "workstation".into();
        p.state.projects[0].machines[0].local = true;
    });
}

pub(super) fn walk(output: Option<&Path>) {
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        // Another machine: the header scenes' host reports itself as `studio`.
        let mut h = header::fixture(output, width, height);
        h.update(|p, _, _| header::chips_on(p));
        if suffix == "wide" {
            capture_both(&mut h, &format!("machine-chip-remote-{suffix}"));
        } else {
            h.capture(&format!("machine-chip-remote-{suffix}"));
        }
        #[cfg(debug_assertions)]
        {
            let (chip, label) = machine_nodes(&mut h);
            let chip = chip.expect("the header names the machine");
            assert!(chip.starts_with("Machine: studio · "), "{chip}");
            assert!(chip.ends_with("Connected"), "{chip}");
            assert!(label.is_none(), "the message box repeats the machine");
        }
        h.update(|p, _, _| p.sidebar = false);
        h.capture(&format!("machine-chip-remote-no-sidebar-{suffix}"));
        #[cfg(debug_assertions)]
        assert!(machine_nodes(&mut h).0.is_some(), "hidden sidebar");

        // This Mac is named by its host name, and says it is this Mac.
        let mut h = header::fixture(output, width, height);
        h.update(|p, _, _| header::chips_on(p));
        this_mac(&mut h);
        h.capture(&format!("machine-chip-this-mac-{suffix}"));
        #[cfg(debug_assertions)]
        assert_eq!(
            machine_nodes(&mut h).0.as_deref(),
            Some("Machine: workstation · This Mac · Connected")
        );
        h.update(|p, _, _| p.sidebar = false);
        h.capture(&format!("machine-chip-this-mac-no-sidebar-{suffix}"));
    }

    // Under 760 the header drops the project and branch and keeps the machine;
    // the message box names the project and branch instead.
    let mut h = header::fixture(output, 720., 600.);
    h.update(|p, _, _| header::chips_on(p));
    h.capture("machine-chip-under-760");
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(
            frame
                .nodes
                .iter()
                .any(|n| n.path.contains("checkout-machine"))
        );
        // The project moves under the message box, so it is named once.
        assert!(frame.nodes.iter().any(|n| {
            n.path.contains("checkout-project") && n.path.contains("message-box-with-environment")
        }));
        assert_eq!(
            frame
                .nodes
                .iter()
                .filter(|n| n.path.contains("checkout-project"))
                .count(),
            1
        );
    }

    // A long model name gives way after the machine label has.
    let mut h = header::fixture(output, 900., 600.);
    h.update(|p, _, _| header::chips_on(p));
    h.change_snapshot(|s| s.model.model_id = LONG_MODEL.into());
    h.capture("machine-runs-on-long-model-narrow");
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        for id in ["composer-send", "thread-model"] {
            assert!(frame.nodes.iter().any(|n| n.path.contains(id)), "{id}");
        }
        assert!(
            !frame
                .nodes
                .iter()
                .any(|n| n.path.contains("message-box-machine"))
        );
    }
    box_chips(output);
}

#[cfg(debug_assertions)]
fn count(h: &mut Harness, id: &str) -> usize {
    h.draw_a11y()
        .nodes
        .iter()
        .filter(|n| n.path.ends_with(id))
        .count()
}

/// The message box names the machine, project, and branch only where the
/// header does not, and shows context use only from the sand level.
fn box_chips(output: Option<&Path>) {
    use plait_client::host::Usage;
    let usage = |used| Usage {
        input: 1,
        output: 1,
        cache_read: 0,
        cache_write: 0,
        reasoning: None,
        total: 2,
        context_used: Some(used),
        context_window: Some(100),
    };
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        // Thread tabs replace the header's chips: all three sit under the box.
        let mut h = header::fixture(output, width, height);
        h.update(|p, _, _| header::chips_on(p));
        h.update(|p, _, _| p.preferences.value.thread_tabs = Some(ThreadTabs::Show));
        h.change_snapshot(|s| s.usage = Some(usage(42)));
        h.capture(&format!("box-chips-tabs-{suffix}"));
        #[cfg(debug_assertions)]
        {
            assert_eq!(count(&mut h, "checkout-machine"), 1, "{suffix}");
            assert_eq!(count(&mut h, "project-name"), 1, "{suffix}");
            // Below the sand level there is no percentage; hover and the
            // accessible description carry it.
            assert_eq!(count(&mut h, "thread-usage"), 0);
            let frame = h.draw_a11y();
            assert!(frame.nodes.iter().any(|n| {
                n.path.contains("thread-model")
                    && n.description
                        .as_deref()
                        .is_some_and(|d| d.contains("42% context"))
            }));
        }

        // Header chips shown: nothing repeats under the box when it is wide.
        let mut h = header::fixture(output, width, height);
        h.update(|p, _, _| header::chips_on(p));
        h.change_snapshot(|s| s.usage = Some(usage(78)));
        h.capture(&format!("box-chips-header-{suffix}"));
        #[cfg(debug_assertions)]
        {
            assert_eq!(count(&mut h, "checkout-machine"), 1, "{suffix}");
            // The sand level draws it.
            assert_eq!(count(&mut h, "thread-usage"), 1);
            // A header with room for the chips leaves the box without them.
            if suffix == "wide" {
                assert_eq!(count(&mut h, "message-box-with-environment"), 0);
            }
        }
    }
}
