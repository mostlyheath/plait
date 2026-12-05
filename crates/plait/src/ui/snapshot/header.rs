//! Both header forms share the same thread, checkout and tab model.
use super::*;
use plait_client::{
    model::Snapshot as GitSnapshot,
    panel::{PanelKind, Scope},
    preferences::ThreadTabs,
};

const PROJECT: &str = "/projects/forecast";

fn checkout_snapshot(branch: &str) -> GitSnapshot {
    GitSnapshot {
        root: Path::new(PROJECT).into(),
        branch: branch.into(),
        changes: vec![plait_client::model::Change {
            path: "src/review.rs".into(),
            original: None,
            index: b' ',
            worktree: b'M',
        }],
        named: true,
        tracking: None,
        plain: false,
        elapsed: Duration::ZERO,
    }
}

pub(super) fn fixture(output: Option<&Path>, width: f32, height: f32) -> Harness {
    let root = Path::new(PROJECT);
    let mut h = Harness::with_host(root, output, width, height, None);
    h.connect(root, false);
    tabs::install(&mut h, 3);
    h.change_snapshot(|s| {
        s.status = ThreadStatus::Idle;
        s.live_text.clear();
        s.tools.clear();
    });
    h.update(|p, _, cx| {
        p.host.connection.status.as_mut().unwrap().protocol_version = 3;
        p.preferences.value.thread_tabs = Some(ThreadTabs::Hide);
        p.host_local = false;
        p.host_workspace.source = super::super::host_workspace::Source::Host(
            plait_client::host::workspace::HostIdentity {
                id: "scene-host".into(),
                name: "studio".into(),
                platform: "darwin".into(),
            },
        );
        p.state.projects[0].machines[0].name = "studio".into();
        p.host.connection.error = None;
        p.state.repository.data.snapshot =
            Load::Ready(Arc::new(checkout_snapshot("retry-forecast")));
        p.workspace.thread_files.inject(
            THREAD,
            root.into(),
            vec![plait_client::git::LineCount {
                path: "src/review.rs".into(),
                added: Some(12),
                removed: Some(3),
                untracked: false,
            }],
        );
        p.themes.forced = Some(false);
        p.apply_theme(cx);
    });
    h
}

/// Turn Header Chips on, for scenes that read the chips with the sidebar open.
pub(super) fn chips_on(plait: &mut Plait) {
    let mut shown = plait.preferences.value.shown();
    shown.header_chips = true;
    plait.preferences.value.set_shown(shown);
}

pub(super) fn chips_off(plait: &mut Plait) {
    let mut shown = plait.preferences.value.shown();
    shown.header_chips = false;
    plait.preferences.value.set_shown(shown);
}

/// Rows enough that the conversation can be scrolled away from its end.
pub(super) fn add_history(h: &mut Harness) -> usize {
    let mut kept = 0;
    h.change_snapshot(|s| {
        kept = s.messages.len();
        s.messages.extend((kept..kept + 40).map(|index| Message {
            id: format!("history-{index}"),
            role: MessageRole::Assistant,
            text: format!("Sample history row {index}. This is a rendering fixture."),
            ..Default::default()
        }));
    });
    kept
}

/// Scroll the conversation off its newest row, as a person reading back does.
pub(super) fn scroll_away(plait: &mut Plait) {
    plait.workspace.live_scroll.scroll_to(ListOffset::default());
}

pub(super) fn walk(output: Option<&Path>) {
    narrow_chip_scenes(output);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = fixture(output, width, height);
        capture_both(&mut h, &format!("header-title-{suffix}"));
        h.update(|p, _, _| p.workspace.panel_change_total = Some("+12 −3".into()));
        h.capture(&format!("header-panel-totals-{suffix}"));
        h.update(|p, _, _| chips_on(p));
        h.capture(&format!("header-chips-on-{suffix}"));
        h.update(|p, _, _| chips_off(p));
        // The panel's commit box has the Commit button, so the header's goes;
        // the panel has no close button of its own, at either width.
        h.update(|p, _, _| {
            let panel = p.tabs.model.panel_mut().unwrap();
            panel.open_on(PanelKind::Changes);
            panel.select_scope(Scope::Uncommitted);
        });
        h.capture(&format!("header-panel-uncommitted-{suffix}"));
        #[cfg(debug_assertions)]
        {
            let frame = h.draw_a11y();
            assert!(
                !frame
                    .nodes
                    .iter()
                    .any(|n| n.label.as_deref() == Some("Commit…")
                        && n.path.contains("sheet-header"))
            );
            assert!(!frame.nodes.iter().any(|n| n.path.ends_with("close-panel")));
        }
        h.update(|p, _, _| p.tabs.model.panel_mut().unwrap().close());
        h.update(|p, _, _| {
            p.host.connection.threads_mut()[0].title = Some(
                "Improve retry handling for forecast requests that reach the upstream rate limit"
                    .into(),
            );
        });
        h.capture(&format!("header-title-narrow-{suffix}"));
        // Working: the end of the conversation is in view, so no pill; scrolled
        // away from it, the pill appears.
        let kept = add_history(&mut h);
        h.change_snapshot(|s| s.status = ThreadStatus::Running);
        h.capture(&format!("header-working-at-end-{suffix}"));
        #[cfg(debug_assertions)]
        assert!(
            !h.draw_a11y()
                .nodes
                .iter()
                .any(|n| n.path.contains("header-state"))
        );
        h.update(|p, _, _| scroll_away(p));
        for (name, state, _label) in [
            ("working", ThreadStatus::Running, "Working"),
            ("approval", ThreadStatus::AwaitingApproval, "Needs approval"),
            ("failed", ThreadStatus::Error, "Failed"),
            ("interrupted", ThreadStatus::Interrupted, "Interrupted"),
        ] {
            h.change_snapshot(|s| {
                s.status = state;
                s.pending_approval = if state == ThreadStatus::AwaitingApproval {
                    thread_snapshot(Path::new(PROJECT), true).pending_approval
                } else {
                    None
                };
            });
            h.capture(&format!("header-{name}-{suffix}"));
            #[cfg(debug_assertions)]
            assert!(
                h.draw_a11y()
                    .nodes
                    .iter()
                    .any(|n| n.path.contains("header-state")
                        && n.value.as_deref().or(n.label.as_deref()) == Some(_label))
            );
        }
        h.change_snapshot(|s| s.messages.truncate(kept));
        h.update(|p, _, _| {
            p.workspace.live_scroll.scroll_to_end();
            p.sidebar = false;
        });
        h.capture(&format!("header-no-sidebar-{suffix}"));
        h.update(|_, window, _| window.toggle_fullscreen());
        h.capture(&format!("header-full-screen-{suffix}"));
        h.update(|p, window, _| {
            window.toggle_fullscreen();
            p.sidebar = true;
        });
        h.change_snapshot(|s| s.status = ThreadStatus::Idle);
        tabs::install(&mut h, 3);
        capture_both(&mut h, &format!("header-tabs-{suffix}"));
        tabs::install(&mut h, 20);
        h.capture(&format!("header-tabs-overflow-{suffix}"));
        worktrees_view::install(&mut h, 3);
        h.capture(&format!("header-worktrees-{suffix}"));
        #[cfg(debug_assertions)]
        assert_project_header(&mut h, "Worktrees");
        h.update(|p, w, cx| {
            p.host.connection.connected = false;
            p.open_draft(w, cx);
        });
        h.capture(&format!("header-draft-{suffix}"));
        #[cfg(debug_assertions)]
        assert_project_header(&mut h, super::super::session::UNTITLED);
    }

    let mut h = fixture(output, 720., 600.);
    h.capture("header-title-compact");
    #[cfg(debug_assertions)]
    {
        // The header has no branch chip; the message box carries it.
        let frame = h.draw_a11y();
        let branches: Vec<_> = frame
            .nodes
            .iter()
            .filter(|n| n.path.contains("checkout-branch"))
            .collect();
        assert!(
            branches
                .iter()
                .all(|n| n.path.contains("message-box-with-environment"))
        );
    }
}

fn narrow_chip_scenes(output: Option<&Path>) {
    // The machine chip comes first and keeps its width, so each breakpoint
    // sits that chip and a gap further out than it did without it.
    for (width, scene, chip_count) in [
        (973., "header-chips-narrow", 2),
        (901., "header-chips-title-minimum", 1),
        (853., "header-chips-project-only", 0),
    ] {
        let mut h = fixture(output, width, 600.);
        h.update(|p, _, _| {
            chips_on(p);
            p.host.connection.threads_mut()[0].title = Some(
                "Queue the status refresh instead of reading it inline when the checkout changes"
                    .into(),
            );
            // Files, not Changes: the commit box would take Commit… out of the row.
            p.tabs
                .model
                .panel_mut()
                .unwrap()
                .open_on(plait_client::panel::PanelKind::Files);
            p.workspace.panel_change_total = Some("+128 −30".into());
            if chip_count == 0 {
                p.preferences.value.sidebar_width = Some(296);
                p.host.connection.threads_mut()[0].status = ThreadStatus::AwaitingApproval;
            }
        });
        if chip_count == 2 {
            capture_both(&mut h, "header-chips-short-names");
            #[cfg(debug_assertions)]
            assert!(assert_chip_labels(&mut h, 2) >= 159.);
        }
        h.update(|p, _, _| {
            p.state.projects[0].name = "forecast-observation-processing-service".into();
            p.state.repository.data.snapshot = Load::Ready(Arc::new(checkout_snapshot(
                "feature/retry-rate-limited-upstream-requests",
            )));
        });
        capture_both(&mut h, scene);
        #[cfg(debug_assertions)]
        {
            let title = assert_chip_labels(&mut h, chip_count);
            if chip_count > 0 {
                assert!(title >= 159., "title width {title}");
            }
            if chip_count == 1 {
                assert!((159.0..=161.0).contains(&title), "title width {title}");
                h.update(|p, _, _| p.host.connection.threads_mut()[0].title = Some("Queue".into()));
                assert!(assert_chip_labels(&mut h, 2) < 160., "short title");
            }
        }
    }
}

#[cfg(debug_assertions)]
fn assert_chip_labels(h: &mut Harness, chip_count: usize) -> f32 {
    let frame = h.draw_a11y();
    let label_width = |id: &str| {
        frame
            .nodes
            .iter()
            .find(|node| node.path.contains("sheet-header") && node.path.ends_with(id))
            .map(|node| f32::from(node.bounds.size.width))
    };
    let project = label_width("project-name");
    let branch = label_width("branch-name");
    // The machine is named whole at every width that keeps a chip row.
    let machine = label_width("machine-name");
    assert!(
        machine.is_some_and(|w| w >= 30.),
        "machine label width {machine:?}"
    );
    assert_eq!(
        project.is_some(),
        chip_count >= 1,
        "project label {project:?}"
    );
    assert_eq!(branch.is_some(), chip_count == 2, "branch label {branch:?}");
    assert!(
        project.is_none_or(|w| w >= 39.),
        "project label width {project:?}"
    );
    assert!(
        branch.is_none_or(|w| w >= 52.),
        "branch label width {branch:?}"
    );
    label_width("header-title.title").expect("thread title")
}

#[core::prelude::v1::test]
fn narrow_header_chips() {
    if isolated("header::narrow_header_chips") {
        let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
        narrow_chip_scenes(output.as_deref());
    }
}

#[cfg(debug_assertions)]
fn assert_project_header(h: &mut Harness, title: &str) {
    let frame = h.draw_a11y();
    assert!(
        frame
            .nodes
            .iter()
            .any(|node| node.path.contains("header-title")
                && node.value.as_deref().or(node.label.as_deref()) == Some(title))
    );
    assert!(!frame.nodes.iter().any(
        |node| node.path.contains("header-state") || node.path.contains("header-panel-toggle")
    ));
}

#[core::prelude::v1::test]
fn header_forms() {
    if isolated("header::header_forms") {
        walk(None);
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn non_thread_views_keep_their_title_with_tabs_enabled() {
    if !isolated("header::non_thread_views_keep_their_title_with_tabs_enabled") {
        return;
    }
    let mut h = fixture(None, 900., 600.);
    h.update(|p, _, _| {
        p.host.connection.connected = false;
        p.preferences.value.thread_tabs = Some(ThreadTabs::Show);
        chips_on(p);
    });
    worktrees_view::install(&mut h, 3);
    assert_project_header(&mut h, "Worktrees");
    h.update(|p, w, cx| p.open_issues(PathBuf::from(PROJECT), w, cx));
    assert_project_header(&mut h, "Linear issues");
    h.update(|p, w, cx| p.open_draft(w, cx));
    assert_project_header(&mut h, super::super::session::UNTITLED);
    let frame = h.draw_a11y();
    assert!(!frame.has_node(Role::TabList, |n| n.label.as_deref() == Some("Open tabs")));
    assert_eq!(
        frame
            .nodes
            .iter()
            .filter(|n| n.path.ends_with("project-name"))
            .count(),
        1,
        "a draft shows its checkout only in the title form"
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn panel_toggle_shows_only_known_checkout_totals() {
    if !isolated("header::panel_toggle_shows_only_known_checkout_totals") {
        return;
    }
    let mut h = fixture(None, 900., 600.);
    let totals = |h: &mut Harness| {
        h.draw_a11y().nodes.into_iter().find_map(|n| {
            n.path
                .ends_with("header-panel-totals")
                .then(|| n.value.or(n.label))
                .flatten()
        })
    };
    assert_eq!(totals(&mut h), None);
    h.update(|p, _, _| p.workspace.panel_change_total = Some("+12 −3".into()));
    assert_eq!(totals(&mut h).as_deref(), Some("+12 −3"));
    h.update(|p, _, _| p.state.repository.data.snapshot = Load::Empty);
    assert_eq!(totals(&mut h), None);
}

#[core::prelude::v1::test]
fn hidden_tabs_keep_their_keys_and_list() {
    if !isolated("header::hidden_tabs_keep_their_keys_and_list") {
        return;
    }
    let mut h = fixture(None, 900., 600.);
    h.update(|p, _, _| p.host.connection.connected = false);
    h.draw();
    h.keystroke("cmd-2");
    h.update(|p, _, _| assert_eq!(p.tabs.model.active(), Some(p.tabs.model.tabs()[1].id())));
    h.keystroke("cmd-shift-\\");
    h.draw();
    h.update(|p, _, _| assert!(p.tabs.list_open));
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.has_node(Role::Menu, |n| n.label.as_deref() == Some("All open tabs")));
        assert!(!frame.has_node(Role::TabList, |n| n.label.as_deref() == Some("Open tabs")));
        assert_eq!(
            frame
                .nodes
                .iter()
                .filter(|n| n.role == Role::MenuItem && n.path.contains("tab-list"))
                .count(),
            3
        );
    }
    h.keystroke("escape");
    h.keystroke("cmd-shift-]");
    h.keystroke("cmd-w");
    h.update(|p, _, _| assert_eq!(p.tabs.model.active(), Some(p.tabs.model.tabs()[1].id())));
    h.keystroke("cmd-shift-t");
    h.update(|p, _, _| assert_eq!(p.tabs.model.tabs().len(), 3));
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn header_pills_reorder_close_and_open_a_draft() {
    if !isolated("header::header_pills_reorder_close_and_open_a_draft") {
        return;
    }
    let mut h = fixture(None, 1380., 860.);
    h.update(|p, _, _| {
        p.host.connection.connected = false;
        p.preferences.value.thread_tabs = Some(ThreadTabs::Show);
    });
    h.draw();
    let frame = h.draw_a11y();
    let tabs: Vec<_> = frame
        .nodes
        .iter()
        .filter(|n| n.role == Role::Tab && n.path.contains("thread-tab-"))
        .map(|n| n.bounds.center())
        .collect();
    assert_eq!(tabs.len(), 3);
    let press = |h: &mut Harness, position| {
        h.pointer(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        }));
    };
    let release = |h: &mut Harness, position| {
        h.pointer(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        }));
    };
    press(&mut h, tabs[1]);
    h.pointer(PlatformInput::MouseMove(MouseMoveEvent {
        position: tabs[0],
        pressed_button: Some(MouseButton::Left),
        modifiers: Default::default(),
    }));
    release(&mut h, tabs[0]);
    h.update(|p, _, _| assert_eq!(p.tabs.rows[0].title, "Run the parser tests"));

    for (button, count) in [("Close Improve retry handling", 2), ("New thread tab", 3)] {
        let position = h
            .draw_a11y()
            .nodes
            .iter()
            .find(|n| n.role == Role::Button && n.label.as_deref() == Some(button))
            .unwrap()
            .bounds
            .center();
        press(&mut h, position);
        release(&mut h, position);
        h.update(|p, _, _| assert_eq!(p.tabs.model.tabs().len(), count, "{button}"));
    }
    h.update(|p, _, _| assert!(p.draft.open));
}

#[cfg(debug_assertions)]
fn header_nodes(h: &mut Harness) -> Vec<(String, Bounds<Pixels>)> {
    h.draw_a11y()
        .nodes
        .iter()
        .filter(|n| n.path.contains("sheet-header"))
        .map(|n| (n.path.clone(), n.bounds))
        .collect()
}

/// Whether the header draws the state pill.
#[cfg(debug_assertions)]
fn pill(h: &mut Harness) -> Option<()> {
    header_nodes(h)
        .iter()
        .any(|(path, _)| path.contains("header-state"))
        .then_some(())
}

/// The first header node whose path ends with `id`.
#[cfg(debug_assertions)]
fn header_bounds(h: &mut Harness, id: &str) -> Option<Bounds<Pixels>> {
    header_nodes(h)
        .into_iter()
        .find(|(path, _)| path.ends_with(id))
        .map(|(_, bounds)| bounds)
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn chips_wait_for_the_sidebar_or_the_switch() {
    if !isolated("header::chips_wait_for_the_sidebar_or_the_switch") {
        return;
    }
    for (width, height) in [(1380., 860.), (900., 600.)] {
        let mut h = fixture(None, width, height);
        let named = |h: &mut Harness| {
            (
                header_bounds(h, "machine-name").is_some(),
                header_bounds(h, "project-name").is_some(),
            )
        };
        // The machine is always first. The project waits for Header Chips
        // while the sidebar's selected row names it.
        assert_eq!(named(&mut h), (true, false), "{width}");
        assert!(
            header_bounds(&mut h, "branch-name").is_some(),
            "branch stays"
        );
        h.update(|p, _, _| chips_on(p));
        assert_eq!(named(&mut h), (true, true), "{width}");
        h.update(|p, _, _| {
            chips_off(p);
            p.sidebar = false;
        });
        assert_eq!(named(&mut h), (true, true), "{width} sidebar hidden");
        // A thread the sidebar does not list keeps the project chip too.
        h.update(|p, _, _| {
            p.sidebar = true;
            let project = p.active_project().checkout.clone();
            p.set_project_collapsed(project, true);
            p.navigation.invalidate_rows();
        });
        assert_eq!(named(&mut h), (true, true), "{width} folded project");
    }
    // Under 760 the header drops the project and branch and keeps the
    // machine; the box keeps the branch and leads with the machine.
    let mut h = fixture(None, 720., 600.);
    let frame = h.draw_a11y();
    assert!(frame.nodes.iter().any(|n| n.path.ends_with("machine-name")));
    assert!(!frame.nodes.iter().any(|n| n.path.ends_with("project-name")));
    assert!(frame.nodes.iter().any(|n| n.path.ends_with("branch-name")));
    h.update(|p, _, _| chips_on(p));
    let frame = h.draw_a11y();
    assert!(frame.nodes.iter().any(|n| n.path.ends_with("machine-name")));
    assert!(frame.nodes.iter().any(|n| n.path.ends_with("project-name")));
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn panel_toggle_stays_put_and_is_the_one_close_control() {
    if !isolated("header::panel_toggle_stays_put_and_is_the_one_close_control") {
        return;
    }
    // Sheets above and below 1020 wide: beside the conversation, and over it.
    for (width, height) in [(1500., 860.), (900., 600.)] {
        let mut h = fixture(None, width, height);
        let closed = header_bounds(&mut h, "header-panel-toggle").expect("toggle");
        h.update(|p, _, _| {
            let panel = p.tabs.model.panel_mut().unwrap();
            panel.open_on(plait_client::panel::PanelKind::Changes);
            panel.select_scope(plait_client::panel::Scope::Uncommitted);
        });
        h.update(|p, _, _| assert!(p.panel_is_open()));
        assert_eq!(
            header_bounds(&mut h, "header-panel-toggle"),
            Some(closed),
            "{width}: the toggle moved when the panel opened"
        );
        let frame = h.draw_a11y();
        assert!(
            !frame.nodes.iter().any(|n| n.path.ends_with("close-panel")),
            "{width}: the panel has its own close button"
        );
        h.update(|p, _, _| assert_eq!(p.panel_fills(), width < 1020.));
        // The header toggle closes it, then Cmd-L opens and closes it again.
        let at = header_bounds(&mut h, "header-panel-toggle")
            .unwrap()
            .center();
        h.pointer(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            click_count: 1,
            ..Default::default()
        }));
        h.pointer(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            click_count: 1,
            ..Default::default()
        }));
        h.update(|p, _, _| assert!(!p.panel_is_open(), "{width}: toggle closes"));
        assert_eq!(header_bounds(&mut h, "header-panel-toggle"), Some(closed));
        h.keystroke("cmd-l");
        h.update(|p, _, _| assert!(p.panel_is_open(), "{width}: Cmd-L opens"));
        h.keystroke("cmd-l");
        h.update(|p, _, _| assert!(!p.panel_is_open(), "{width}: Cmd-L closes"));
    }
    // With no thread open the header has no toggle, so the panel keeps its own.
    for (width, height) in [(1500., 860.), (900., 600.)] {
        let mut h = fixture(None, width, height);
        h.update(|p, w, cx| {
            p.host.connection.connected = false;
            p.open_draft(w, cx);
            p.show_tab(crate::ui::Workspace::Changes, w, cx);
        });
        h.update(|p, _, _| assert!(p.panel_is_open()));
        let frame = h.draw_a11y();
        assert!(
            !frame
                .nodes
                .iter()
                .any(|n| n.path.ends_with("header-panel-toggle"))
        );
        assert_eq!(
            frame
                .nodes
                .iter()
                .filter(|n| n.path.ends_with("close-panel"))
                .count(),
            1,
            "{width}"
        );
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn working_pill_appears_only_out_of_view_and_moves_nothing() {
    if !isolated("header::working_pill_appears_only_out_of_view_and_moves_nothing") {
        return;
    }
    for (width, height) in [(1380., 860.), (900., 600.)] {
        let mut h = fixture(None, width, height);
        add_history(&mut h);
        h.change_snapshot(|s| s.status = ThreadStatus::Running);
        let ids = [
            "header-title.title",
            "checkout-branch",
            "header-git-step",
            "header-panel-toggle",
        ];
        let before: Vec<_> = ids.iter().map(|id| header_bounds(&mut h, id)).collect();
        assert!(before.iter().all(Option::is_some), "{width}: {before:?}");
        assert!(pill(&mut h).is_none(), "end in view");
        h.update(|p, _, _| scroll_away(p));
        assert!(pill(&mut h).is_some(), "{width}: scrolled away");
        let after: Vec<_> = ids.iter().map(|id| header_bounds(&mut h, id)).collect();
        assert_eq!(before, after, "{width}: the pill moved something");
        h.update(|p, _, _| p.workspace.live_scroll.scroll_to_end());
        assert!(pill(&mut h).is_none(), "back at the end");
        // The other states show wherever the conversation is scrolled.
        for state in [
            ThreadStatus::AwaitingApproval,
            ThreadStatus::Error,
            ThreadStatus::Interrupted,
        ] {
            h.change_snapshot(|s| {
                s.status = state;
                s.pending_approval = if state == ThreadStatus::AwaitingApproval {
                    thread_snapshot(Path::new(PROJECT), true).pending_approval
                } else {
                    None
                };
            });
            assert!(pill(&mut h).is_some(), "{state:?}");
        }
    }
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn commit_step_waits_while_the_panel_shows_the_commit_box() {
    if !isolated("header::commit_step_waits_while_the_panel_shows_the_commit_box") {
        return;
    }
    let mut h = fixture(None, 1500., 860.);
    let commit = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some("Commit…"))
    };
    assert!(commit(&mut h));
    for (kind, scope, shown) in [
        (PanelKind::Changes, Scope::Uncommitted, false),
        (PanelKind::Files, Scope::Uncommitted, true),
        (PanelKind::History, Scope::Uncommitted, true),
    ] {
        h.update(|p, _, _| {
            let panel = p.tabs.model.panel_mut().unwrap();
            panel.open_on(kind);
            panel.select_scope(scope);
        });
        assert_eq!(commit(&mut h), shown, "{kind:?}");
    }
    // Cmd-Shift-C still takes the person to the commit message.
    h.update(|p, _, _| {
        p.tabs.model.panel_mut().unwrap().open_on(PanelKind::Files);
    });
    h.keystroke("cmd-shift-c");
    h.update(|p, window, cx| {
        assert_eq!(p.panel_kind(), Some(PanelKind::Changes));
        assert!(
            p.workspace
                .commit_message
                .focus_handle(cx)
                .is_focused(window)
        );
    });
}
