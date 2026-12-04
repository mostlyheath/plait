//! Step 48: a Linear issue's `⋯` menu, label chips that show on hover and
//! focus, Refresh in the palette, the machine menu's find field only for a
//! long list, and no idle update note.
use super::issues::{linked, open, thread_from_issue, writable};
use super::*;
use plait_client::{linear_issues::Load as IssueLoad, machines::Transport};

const ACTIONS: &str = "Actions for PLA-142";

/// A linked project, one issue shown, and a host that edits issues.
fn issue_harness(repo: &Path, output: Option<&Path>, width: f32, height: f32) -> Harness {
    let mut h = Harness::new(repo, output, width, height);
    h.connect(repo, false);
    open(&mut h);
    writable(&mut h, true);
    h
}

/// Saved machines up to `total`, counting this Mac.
fn machines(h: &mut Harness, total: usize) {
    h.update(|p, _, _| {
        let list = &mut p.preferences.value.machines;
        *list = Default::default();
        for n in 1..total {
            list.add(
                format!("Sample machine {n}"),
                Transport::Tailnet {
                    host: format!("sample-{n}"),
                    port: 7744,
                },
            )
            .unwrap();
        }
    });
}

fn open_menu(h: &mut Harness) {
    h.update(|p, window, cx| p.open_machine_picker(window, cx));
    h.draw();
}

fn close_menu(h: &mut Harness) {
    h.update(|p, window, cx| p.close_machine_menu(window, cx));
    h.draw();
}

#[cfg(debug_assertions)]
fn has_search(h: &mut Harness) -> bool {
    h.draw_a11y().has_node(Role::SearchInput, |n| {
        n.label.as_deref() == Some("Find a machine")
    })
}

#[cfg(debug_assertions)]
fn has_path(h: &mut Harness, id: &str) -> bool {
    h.draw_a11y().nodes.iter().any(|n| n.path.contains(id))
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn edit_and_open_in_linear_are_one_menu_on_the_issue() {
    if !isolated("step48::edit_and_open_in_linear_are_one_menu_on_the_issue") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-step48-menu-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = issue_harness(&repo, None, 1380., 860.);
    // At rest: the `⋯` button, and neither action, and no attachments line.
    assert!(super::settings_lists::offered(&mut h, ACTIONS));
    assert!(!super::settings_lists::offered(&mut h, "Edit"));
    assert!(!super::settings_lists::offered(&mut h, "Open in Linear"));
    assert!(!has_path(&mut h, "issue-attachments"));
    assert!(!h.draw_a11y().nodes.iter().any(|n| {
        n.value
            .as_deref()
            .is_some_and(|v| v.starts_with("Attachments"))
    }));

    // Pointer: opens, Escape closes the menu alone and gives focus back.
    super::settings_lists::click_label(&mut h, ACTIONS);
    h.update(|p, _, _| assert_eq!(p.navigation.menu.as_deref(), Some("issue-actions")));
    assert!(super::settings_lists::offered(&mut h, "Edit"));
    assert!(super::settings_lists::offered(&mut h, "Open in Linear"));
    h.keystroke("escape");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(p.issues_visible(), "Escape closed only the menu");
    });
    assert!(!super::settings_lists::offered(&mut h, "Edit"));

    // Keyboard: Return and Space open it from the button.
    for key in ["enter", "space"] {
        super::settings_lists::activate(&mut h, key);
        h.update(|p, _, _| {
            assert_eq!(
                p.navigation.menu.as_deref(),
                Some("issue-actions"),
                "{key} opens the menu"
            )
        });
        h.keystroke("escape");
    }

    // Each entry reaches its handler and closes the menu first.
    super::settings_lists::click_label(&mut h, ACTIONS);
    super::settings_lists::click_label(&mut h, "Edit");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(
            p.issues.edit_asked_for_scene(),
            "Edit started reading the issue"
        );
    });
    super::settings_lists::click_label(&mut h, ACTIONS);
    super::settings_lists::click_label(&mut h, "Open in Linear");
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));

    // A host that cannot edit leaves the menu with the one entry.
    h.update(|p, _, _| {
        p.issues.view.issue_writes = false;
    });
    super::settings_lists::click_label(&mut h, ACTIONS);
    assert!(!super::settings_lists::offered(&mut h, "Edit"));
    assert!(super::settings_lists::offered(&mut h, "Open in Linear"));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn label_chips_are_present_and_hovering_the_issue_moves_nothing() {
    if !isolated("step48::label_chips_are_present_and_hovering_the_issue_moves_nothing") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-step48-chips-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (width, height) in [(1380., 860.), (900., 600.)] {
        let mut h = issue_harness(&repo, None, width, height);
        let chip = |h: &mut Harness| {
            h.draw_a11y()
                .nodes
                .iter()
                .any(|n| n.path.contains("issue-label") && n.value.as_deref() == Some("host"))
        };
        // Drawn in the tree and holding their place at rest; the status and
        // priority are separate, and are never hidden.
        assert!(chip(&mut h), "the label chip is in the tree at {width}");
        assert!(super::settings_lists::offered(
            &mut h,
            "Status: In Progress"
        ));
        assert!(
            h.draw_a11y()
                .nodes
                .iter()
                .any(|n| n.path.contains("issue-facts")
                    && n.value.as_deref().is_some_and(|v| v.contains("Alex")))
        );
        super::settings_lists::assert_button_keeps_its_place(&mut h, ACTIONS);
        assert!(chip(&mut h));
        // The same through the whole menu open and closed.
        super::settings_lists::click_label(&mut h, ACTIONS);
        h.keystroke("escape");
        assert!(chip(&mut h));
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn refresh_is_in_the_palette_and_in_the_view_only_after_a_failed_list() {
    if !isolated("step48::refresh_is_in_the_palette_and_in_the_view_only_after_a_failed_list") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-step48-refresh-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let item = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, window, cx| {
                p.command_items(window, cx)
                    .into_iter()
                    .find(|item| item.title.as_ref() == "Refresh issues")
                    .map(|item| item.enabled)
            })
            .unwrap()
    };
    // Not listed where there is no issues view.
    let mut plain = Harness::new(&repo, None, 1380., 860.);
    plain.connect(&repo, false);
    assert_eq!(item(&mut plain), None);
    drop(plain);

    let mut h = issue_harness(&repo, None, 1380., 860.);
    assert_eq!(item(&mut h), Some(true));
    assert!(!super::settings_lists::offered(&mut h, "Refresh"));
    // Running it reads the list again.
    h.update(|p, w, cx| {
        let origin = p.machines.active.clone();
        p.run_command(
            &origin,
            super::super::commands::Command::RefreshIssues,
            None,
            w,
            cx,
        );
    });
    h.update(|p, _, _| assert_eq!(p.issues.view.list, IssueLoad::Loading));
    // A failed list puts the button back, and it works.
    h.update(|p, _, _| p.issues.view.list = IssueLoad::Failed);
    assert!(super::settings_lists::offered(&mut h, "Refresh"));
    super::settings_lists::click_label(&mut h, "Refresh");
    h.update(|p, _, _| assert_eq!(p.issues.view.list, IssueLoad::Loading));
    // A project with no link can still read the link again; a signed-out
    // account cannot, so the entry is listed and held.
    h.update(|p, _, _| p.issues.view.binding = Some(None));
    assert_eq!(item(&mut h), Some(true));
    h.update(|p, _, _| p.linear.account.auth = plait_client::linear_settings::Auth::SignedOut);
    assert_eq!(item(&mut h), Some(false));
    // Not while disconnected.
    h.update(|p, _, _| p.host.connection.connected = false);
    assert_eq!(item(&mut h), None);
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_machine_menu_has_a_find_field_only_above_eight_machines() {
    if !isolated("step48::the_machine_menu_has_a_find_field_only_above_eight_machines") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-step48-find-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    h.connect(&repo, false);
    for (total, field) in [(1, false), (3, false), (8, false), (9, true), (12, true)] {
        machines(&mut h, total);
        open_menu(&mut h);
        assert_eq!(has_search(&mut h), field, "{total} machines");
        h.update(|p, w, cx| {
            assert_eq!(p.machines.search.is_some(), field);
            if field {
                assert!(
                    p.machines
                        .search
                        .as_ref()
                        .unwrap()
                        .focus_handle(cx)
                        .is_focused(w)
                );
            } else {
                assert!(p.machine_menu_focus.is_focused(w), "the menu holds focus");
            }
        });
        if field {
            // Typing searches where the field shows.
            h.update(|p, _, cx| {
                let search = p.machines.search.clone().unwrap();
                search.update(cx, |field, cx| field.set_text("Sample machine 8", cx));
            });
            h.draw();
            let rows = h
                .draw_a11y()
                .nodes
                .iter()
                .filter(|n| n.path.contains("machine-use-"))
                .count();
            assert_eq!(rows, 1, "the filter keeps one machine");
        } else {
            // The arrow keys and Return still work with no field.
            h.keystroke("down");
            h.update(|p, _, _| {
                assert!(p.machines.cursor.is_some());
                assert_eq!(p.navigation.menu.as_deref(), Some("machines"));
            });
        }
        // Escape closes it and focus returns to the control.
        h.keystroke("escape");
        h.update(|p, w, _| {
            assert!(p.navigation.menu.is_none());
            assert!(p.machine_trigger.is_focused(w));
            assert!(p.machines.search.is_none());
        });
    }
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn updates_draw_no_note_until_a_check_has_a_result() {
    if !isolated("step48::updates_draw_no_note_until_a_check_has_a_result") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-step48-update-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 1380., 860.);
    h.connect(&repo, false);
    h.update(|p, window, cx| p.show_settings(true, window, cx));
    h.settle();
    assert!(super::settings_lists::offered(&mut h, "Check for Updates"));
    assert!(
        !has_path(&mut h, "update-status-note"),
        "idle draws no note"
    );
    // A person's own check that finds nothing says so.
    h.update(|p, _, _| p.updates = super::super::update::UpdateState::Current);
    assert!(has_path(&mut h, "update-status-note"));
    // And a check that is running draws none.
    h.update(|p, _, _| p.updates = super::super::update::UpdateState::Checking);
    assert!(!has_path(&mut h, "update-status-note"));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Only these scenes, for reviewing their layout.
#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn step48_snapshots() {
    if !isolated("step48::step48_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-step48-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let out = Some(output.as_path());
        // The list, at rest and with the pointer over a row.
        let mut h = Harness::new(&repo, out, width, height);
        h.connect(&repo, false);
        open(&mut h);
        linked(&mut h, false, false);
        h.capture(&format!("step48-issues-list-rest-{suffix}"));
        #[cfg(debug_assertions)]
        {
            super::settings_lists::hover_label(
                &mut h,
                "PLA-142 Retry rate-limited requests with backoff, In Progress",
            );
            h.capture(&format!("step48-issues-list-hover-{suffix}"));
        }
        // One issue: at rest, hovered, and with the menu open.
        let mut h = issue_harness(&repo, out, width, height);
        h.capture(&format!("step48-issue-rest-{suffix}"));
        #[cfg(debug_assertions)]
        {
            super::settings_lists::hover_label(&mut h, ACTIONS);
            h.capture(&format!("step48-issue-hover-{suffix}"));
            super::settings_lists::click_label(&mut h, ACTIONS);
            h.capture(&format!("step48-issue-menu-{suffix}"));
        }
        // The line under a thread started from an issue.
        let mut h = Harness::new(&repo, out, width, height);
        h.connect(&repo, false);
        thread_from_issue(&mut h);
        h.capture(&format!("step48-thread-line-{suffix}"));
        // The machine menu, short and long.
        for (name, total) in [("few", 3), ("many", 10)] {
            let mut h = Harness::with_host(&repo, out, width, height, None);
            h.connect(&repo, false);
            machines(&mut h, total);
            open_menu(&mut h);
            h.capture(&format!("step48-machine-menu-{name}-{suffix}"));
            close_menu(&mut h);
        }
        // Add a machine.
        let mut h = Harness::new(&repo, out, width, height);
        h.connect(&repo, false);
        h.update(|p, window, cx| p.open_add_machine(window, cx));
        h.capture(&format!("step48-add-machine-{suffix}"));
        // Updates at rest.
        let mut h = Harness::new(&repo, out, width, height);
        h.connect(&repo, false);
        h.update(|p, window, cx| p.show_settings(true, window, cx));
        h.settle();
        h.capture(&format!("step48-updates-idle-{suffix}"));
    }
    std::fs::remove_dir_all(scratch).unwrap();
}
