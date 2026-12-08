//! Project settings opens on its commands. Build output is under Advanced and
//! the Pi agent's long lists fold behind their card rows, closed every time the
//! page opens; a row's `Open folder` keeps its place and shows on hover and focus.
use super::*;
use crate::ui::settings_agent::AgentView;
use plait_client::host::{agent::*, build_output::Info};

/// Enough skills to fold, an instruction file, a template, and a problem.
fn resources(checkout: &Path) -> AgentResources {
    let skill = |index: usize| Skill {
        name: format!("sample-skill-{index:02}"),
        description: "A sample skill description.".into(),
        origin: Origin::User,
        path: format!("/opt/sample-agent/skills/sample-skill-{index:02}/SKILL.md").into(),
        model_invocation: true,
    };
    AgentResources {
        checkout: checkout.into(),
        trusted: true,
        instructions: Some(Instructions {
            path: "/opt/sample-agent/AGENTS.md".into(),
            bytes: 2150,
        }),
        skills: (0..15).map(skill).collect(),
        templates: vec![Template {
            name: "review".into(),
            description: "Review a change".into(),
            argument_hint: Some("<path> [focus]".into()),
            origin: Origin::User,
            path: "/opt/sample-agent/prompts/review.md".into(),
        }],
        problems: vec![Problem {
            path: Some("/opt/sample-agent/skills/broken/SKILL.md".into()),
            message: "description is required".into(),
        }],
        mcp_servers: vec![],
    }
}

fn build_info(checkout: &Path) -> Info {
    Info {
        schema: 1,
        worktree_build_output_v1: true,
        policy: serde_json::from_value(serde_json::json!({
            "schema": 1, "project": checkout,
            "identity": {"dev": "1", "ino": "1"},
            "revision": 1, "paths": ["target"]
        }))
        .unwrap(),
        suggestions: vec!["runtime/node_modules".into()],
        seed: Some(
            serde_json::from_value(serde_json::json!({
                "bytes": 2_576_980_378u64, "files": 130_000, "verified_at": 1
            }))
            .unwrap(),
        ),
    }
}

/// Project settings with everything loaded. All state is injected.
fn open(h: &mut Harness) {
    h.update(|p, w, cx| {
        p.show_project_settings(w, cx);
        p.prepare_build_settings(cx);
    });
    h.update(|p, _, _| {
        let key = (p.host.connection.epoch, p.settings_checkout().to_owned());
        let checkout = key.1.clone();
        p.policy.key = Some(key.clone());
        p.policy.value = Some(plait_client::host::policy::CommandPolicy::Sandboxed);
        p.policy.busy = false;
        p.policy.note = None;
        let state = p.project_agent_mut();
        state.key = Some(key);
        state.busy = false;
        state.note = None;
        state.view = Some(Arc::new(AgentView::new(resources(&checkout))));
        p.build_output.busy = false;
        p.build_output.note = None;
        p.build_output.info = Some(build_info(&checkout));
        p.settings_scroll.set_offset(point(px(0.), px(0.)));
    });
    h.draw();
}

fn advanced(h: &mut Harness, open: bool) {
    h.update(|p, _, _| p.settings_project_advanced = open);
    h.draw();
}

fn bottom(h: &mut Harness) {
    h.update(|p, _, _| p.settings_scroll.set_offset(point(px(0.), px(-10000.))));
}

/// Every scene here, for the picture run.
pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let scene = |build: &dyn Fn(&mut Harness), name: &str| {
        let mut h = Harness::new(repo, out, width, height);
        h.connect(repo, false);
        build(&mut h);
        h.capture(&format!("project-{name}-{suffix}"));
    };
    scene(&open, "rest");
    scene(
        &|h| {
            open(h);
            advanced(h, true);
            bottom(h);
        },
        "advanced",
    );
    scene(
        &|h| {
            open(h);
            advanced(h, true);
            super::settings_lists::hover_label(h, "Open folder");
        },
        "advanced-hover",
    );
    scene(
        &|h| {
            open(h);
            h.update(|p, _, _| {
                p.project_agent_mut().note = Some("The host did not answer. Try again.".into());
                p.project_agent_mut().view = None;
            });
        },
        "failed",
    );
}

/// Only these scenes, for reviewing their layout quickly.
#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn settings_project_snapshots() {
    if !isolated("settings_project::settings_project_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-project-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        walk(&repo, Some(&output), suffix, width, height);
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
fn has(h: &mut Harness, label: &str) -> bool {
    super::settings_lists::offered(h, label)
}

/// Whether a node whose path names `id` is drawn.
#[cfg(debug_assertions)]
fn has_path(h: &mut Harness, id: &str) -> bool {
    h.draw_a11y().nodes.iter().any(|n| n.path.contains(id))
}

/// Click the control whose element id is `id`: a label such as `Refresh`
/// also names controls on other sections.
#[cfg(debug_assertions)]
fn click_id(h: &mut Harness, id: &str) {
    let find = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .find(|n| {
                n.role == Role::Button
                    && ((n.path.contains(id) && !n.path.contains("agent-row-open"))
                        || n.label.as_deref() == Some(id))
            })
            .unwrap_or_else(|| panic!("{id} is drawn"))
            .bounds
    };
    // The page scrolls inside its modal: bring the control into view first.
    let bounds = find(h);
    let view = h
        .window
        .update(&mut h.cx, |p, _, _| p.settings_scroll.bounds())
        .unwrap();
    if bounds.bottom() > view.bottom() || bounds.top() < view.top() {
        h.update(|p, _, _| {
            let offset = p.settings_scroll.offset();
            p.settings_scroll.set_offset(point(
                offset.x,
                offset.y + view.top() + px(80.) - bounds.top(),
            ));
        });
    }
    let at = find(h).center();
    super::settings_modal::click(h, f32::from(at.x), f32::from(at.y));
}

#[cfg(debug_assertions)]
fn harness(repo: &Path) -> Harness {
    let mut h = super::settings_pages::settings_harness(repo, None, 1380., 2600.);
    h.connect(repo, false);
    open(&mut h);
    h
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn advanced_starts_closed_and_holds_what_moved_under_it() {
    if !isolated("settings_project::advanced_starts_closed_and_holds_what_moved_under_it") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-project-adv-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo);
    let folders = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .filter(|n| n.label.as_deref() == Some("Open folder"))
            .count()
    };
    let moved = ["Remove", "Approve"];
    // At rest the page has commands, the Pi agent card (with Refresh,
    // Instructions, folded lists, and Problems), and the Advanced toggle.
    assert!(has(&mut h, "Sandboxed") && has(&mut h, "Trusted"));
    assert!(has(&mut h, "Advanced"));
    for label in moved {
        assert!(!has(&mut h, label), "{label} is under Advanced");
    }
    assert!(
        !has_path(&mut h, "build-refresh"),
        "build Refresh is under Advanced"
    );
    assert!(!has(&mut h, "Show all 15"), "skills list starts folded");
    assert!(
        has_path(&mut h, "agent-refresh"),
        "Pi setup header holds Refresh"
    );
    // Instructions and the visible problem, not the folded skills/templates lists.
    assert_eq!(folders(&mut h), 2);
    assert!(
        h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.value.as_deref() == Some("description is required")),
        "a problem stays in view"
    );

    // The toggle opens Advanced with the pointer, and closes and opens by key.
    click_id(&mut h, "Advanced");
    h.update(|p, _, _| assert!(p.settings_project_advanced));
    for label in moved {
        assert!(has(&mut h, label), "{label} after opening Advanced");
    }
    assert!(has_path(&mut h, "build-refresh"));
    super::settings_lists::activate(&mut h, "enter");
    h.update(|p, _, _| assert!(!p.settings_project_advanced, "Enter closes it"));
    assert!(!has_path(&mut h, "build-refresh"));
    super::settings_lists::activate(&mut h, "space");
    h.update(|p, _, _| assert!(p.settings_project_advanced, "Space opens it"));

    // Build output: Refresh, Remove, and the suggestion's Approve reach the host.
    for (label, id) in [
        ("Refresh", "build-refresh"),
        ("Remove", "build-remove"),
        ("Approve", "build-approve"),
    ] {
        h.update(|p, _, _| {
            // Refresh can replace the loaded choices, so each click gets its own fixture.
            p.build_output.info = Some(build_info(p.settings_checkout()));
            // The host's answer replaces this note, whatever the answer is.
            p.build_output.note = Some("not run".into());
            p.build_output.busy = false;
        });
        click_id(&mut h, id);
        h.update(|p, _, _| {
            assert!(
                p.build_output.busy || p.build_output.note.as_deref() != Some("not run"),
                "{label} was not run"
            )
        });
    }
    // The Pi agent's lists fold behind their row; opening it reveals Show all.
    h.update(|p, _, _| p.build_output.busy = false);
    click_id(&mut h, "agent-lists-toggle");
    h.update(|p, _, _| assert!(p.settings_project_skills));
    assert!(has(&mut h, "Show all 15"));
    assert!(folders(&mut h) > 2);
    click_id(&mut h, "Show all 15");
    h.update(|p, _, _| assert!(p.project_agent().expanded));
    assert!(!has(&mut h, "Show all 15"));
    assert!(folders(&mut h) > 2);

    // Closed again every time the page opens, and for another project.
    h.update(|p, w, cx| {
        p.settings_project_mcp = true;
        p.show_settings(false, w, cx);
        p.show_project_settings(w, cx);
        assert!(!p.settings_project_advanced, "reopened closed");
        assert!(!p.settings_project_mcp, "mcp fold reopened closed");
        assert!(!p.settings_project_skills, "skills fold reopened closed");
        p.settings_project_advanced = true;
        p.settings_project_mcp = true;
        p.settings_project_skills = true;
        let other = p.settings_checkout().join("other");
        p.show_settings_for_project(other, w, cx);
        assert!(!p.settings_project_advanced, "another project opens closed");
        assert!(!p.settings_project_mcp, "another project closes mcp fold");
        assert!(
            !p.settings_project_skills,
            "another project closes skills fold"
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn open_folder_keeps_its_place_and_is_named() {
    if !isolated("settings_project::open_folder_keeps_its_place_and_is_named") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-project-folder-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo);
    h.update(|p, _, _| p.settings_project_skills = true);
    h.draw();
    // It is in the accessibility tree at rest, so keyboard and screen-reader
    // users reach it without the pointer.
    let frame = h.draw_a11y();
    let named = frame
        .nodes
        .iter()
        .filter(|n| n.role == Role::Button && n.label.as_deref() == Some("Open folder"))
        .count();
    assert!(named >= 4, "Open folder buttons: {named}");
    // The pointer over a row moves nothing.
    super::settings_lists::assert_button_keeps_its_place(&mut h, "Open folder");
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn refresh_is_in_the_palette_and_on_the_page_only_after_a_failed_read() {
    if !isolated(
        "settings_project::refresh_is_in_the_palette_and_on_the_page_only_after_a_failed_read",
    ) {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-project-refresh-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo);
    let item = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, window, cx| {
                p.command_items(window, cx)
                    .into_iter()
                    .find(|item| item.title.as_ref() == "Refresh agent setup")
                    .map(|item| item.enabled)
            })
            .unwrap()
    };
    assert_eq!(item(&mut h), Some(true), "listed in the palette");
    assert!(
        has_path(&mut h, "agent-refresh"),
        "Refresh sits on the Pi setup header row"
    );
    // Running it reads the setup again (the read itself is skipped in tests,
    // but it re-keys the state to this connection and checkout).
    h.update(|p, _, _| p.project_agent_mut().key = None);
    h.update(|p, w, cx| {
        let origin = p.machines.active.clone();
        p.run_command(
            &origin,
            super::super::commands::Command::RefreshAgentSetup,
            None,
            w,
            cx,
        );
    });
    h.update(|p, _, _| assert!(p.project_agent().key.is_some(), "a read was started"));
    // A read in progress holds it.
    h.update(|p, _, _| {
        p.project_agent_mut().busy = true;
        p.project_agent_mut().note = None;
    });
    assert_eq!(item(&mut h), Some(false));
    // A failed read puts the button back on the page.
    h.update(|p, _, _| {
        p.project_agent_mut().busy = false;
        p.project_agent_mut().note = Some("The host did not answer.".into());
    });
    assert!(has_path(&mut h, "agent-refresh"));
    // The palette cannot open over Settings, so it is listed once they close.
    h.update(|p, w, cx| p.show_settings(false, w, cx));
    assert_eq!(item(&mut h), Some(true));
    // Not while disconnected.
    h.update(|p, _, _| p.host.connection.connected = false);
    assert_eq!(item(&mut h), None);
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_page_has_no_worktrees_row_and_the_other_routes_remain() {
    if !isolated("settings_project::the_page_has_no_worktrees_row_and_the_other_routes_remain") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-project-worktrees-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo);
    advanced(&mut h, true);
    assert!(!has(&mut h, "Worktrees"), "the row is gone");
    // File → Worktrees is an action in the table, so the palette lists it.
    let listed = h
        .window
        .update(&mut h.cx, |p, window, cx| {
            p.command_items(window, cx)
                .iter()
                .any(|item| item.title.as_ref() == "Worktrees")
        })
        .unwrap();
    assert!(listed, "Worktrees is in the palette");
    // The sidebar's project menu has it whether or not the host is connected.
    for connected in [true, false] {
        h.update(|p, w, cx| {
            p.host.connection.connected = connected;
            p.show_settings(false, w, cx);
            let checkout = p.state.projects[0].checkout.clone();
            p.open_row_menu(format!("project:{}", checkout.display()), w, cx);
        });
        assert!(
            has(&mut h, "Worktrees"),
            "project menu, connected={connected}"
        );
    }
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}
