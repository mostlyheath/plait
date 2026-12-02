//! The window names its machine in the header and the message box.
use super::*;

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
            let label = label.expect("the message box names the machine");
            assert!(label.starts_with("Runs on studio · "), "{label}");
        }
        h.update(|p, _, _| p.sidebar = false);
        h.capture(&format!("machine-chip-remote-no-sidebar-{suffix}"));
        #[cfg(debug_assertions)]
        assert!(machine_nodes(&mut h).0.is_some(), "hidden sidebar");

        // This Mac is named by its host name, and says it is this Mac.
        let mut h = header::fixture(output, width, height);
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

    // Under 760 the header drops the project and branch and keeps the machine.
    let mut h = header::fixture(output, 720., 600.);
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
        assert!(
            !frame
                .nodes
                .iter()
                .any(|n| n.path.contains("checkout-project"))
        );
    }

    // A long model name gives way after the machine label has.
    let mut h = header::fixture(output, 900., 600.);
    h.change_snapshot(|s| s.model.model_id = LONG_MODEL.into());
    h.capture("machine-runs-on-long-model-narrow");
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        for id in ["composer-send", "thread-model", "message-box-machine"] {
            assert!(frame.nodes.iter().any(|n| n.path.contains(id)), "{id}");
        }
    }
}
