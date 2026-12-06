//! Settings pages: six tabs, the connection line only when it is needed,
//! Advanced closed on every open, and the routes that used to name the
//! Agents, Linear, and About pages.
use super::*;

/// Settings scenes inject their host state and only need repository reads.
pub(super) fn settings_harness(
    repo: &Path,
    out: Option<&Path>,
    width: f32,
    height: f32,
) -> Harness {
    let client = test_host::TestHost::read_client(std::env::temp_dir());
    Harness::with_client(repo, out, width, height, None, client)
}

fn open(h: &mut Harness, tab: SettingsTab) {
    h.update(|p, window, cx| {
        p.show_settings(true, window, cx);
        p.settings_tab = tab;
    });
    h.settle();
}

/// The newest protocol, so every host-gated control is offered.
fn modern_host(h: &mut Harness) {
    h.update(|p, _, cx| {
        p.host.connection.status.as_mut().unwrap().protocol_version = 6;
        p.inject_harnesses(Some(claude_harnesses("ready", None)));
        cx.notify();
    });
}

#[cfg(debug_assertions)]
fn labels(frame: &super::super::a11y::A11yFrame, role: Role) -> Vec<String> {
    frame
        .nodes
        .iter()
        .filter(|node| node.role == role)
        .filter_map(|node| node.label.clone())
        .collect()
}

#[cfg(debug_assertions)]
fn says(frame: &super::super::a11y::A11yFrame, text: &str) -> bool {
    frame
        .nodes
        .iter()
        .any(|node| node.value.as_deref().is_some_and(|v| v.contains(text)))
}

/// Whether a control with this name is drawn, whatever its role.
#[cfg(debug_assertions)]
fn has_button(frame: &super::super::a11y::A11yFrame, label: &str) -> bool {
    frame
        .nodes
        .iter()
        .any(|node| node.label.as_deref() == Some(label))
}

#[cfg(debug_assertions)]
fn has_button_starting(frame: &super::super::a11y::A11yFrame, label: &str) -> bool {
    frame
        .nodes
        .iter()
        .any(|node| node.label.as_deref().is_some_and(|l| l.starts_with(label)))
}

/// The pages with Advanced closed and open, the disconnected frame, and the
/// foot line with an update on offer. All state is injected.
pub(super) fn walk(harness: &mut Harness, repository: &Path, suffix: &str) {
    harness.connect(repository, false);
    modern_host(harness);
    harness.update(|p, _, _| {
        p.naming.sync(p.host.connection.epoch);
        p.naming.saved = Some(plait_client::host::thread_naming::Settings::default());
    });
    open(harness, SettingsTab::NewThreads);
    capture_both(harness, &format!("pages-new-threads-{suffix}"));
    harness.update(|p, _, _| p.settings_scroll.scroll_to_top_of_item(1));
    harness.capture(&format!("pages-new-threads-agents-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.insert(SettingsTab::NewThreads);
    });
    harness.draw();
    harness.update(|p, _, _| p.settings_scroll.scroll_to_bottom());
    harness.capture(&format!("pages-new-threads-advanced-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.clear();
        p.settings_scroll.set_offset(point(px(0.), px(0.)));
    });

    open(harness, SettingsTab::Providers);
    harness.update(|p, _, _| {
        p.linear.account.auth = plait_client::linear_settings::Auth::SignedOut;
        p.settings_scroll.scroll_to_top_of_item(1);
    });
    harness.capture(&format!("pages-providers-linear-{suffix}"));
    harness.update(|p, _, _| p.settings_scroll.set_offset(point(px(0.), px(0.))));
    harness.capture(&format!("pages-providers-{suffix}"));

    open(harness, SettingsTab::Machines);
    harness.update(|p, _, cx| {
        p.host.connection.has_build_cache = true;
        let epoch = p.host.connection.epoch;
        p.machines.build_cache.sync(epoch);
        p.machines.build_cache.complete_status(
            epoch,
            Ok(plait_client::host::build_cache::Status {
                schema: 1,
                total_bytes: 4_200_000_000,
                idle_bytes: 4_200_000_000,
                thread_count: 2,
                active_count: 0,
                cap_bytes: 20_000_000_000,
                measuring: false,
            }),
        );
        cx.notify();
    });
    harness.capture(&format!("pages-machines-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.insert(SettingsTab::Machines);
    });
    harness.capture(&format!("pages-machines-advanced-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.clear();
        p.host.connection.has_build_cache = false;
    });

    open(harness, SettingsTab::Appearance);
    capture_both(harness, &format!("pages-appearance-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.insert(SettingsTab::Appearance);
    });
    harness.draw();
    harness.update(|p, _, _| p.settings_scroll.scroll_to_bottom());
    capture_both(harness, &format!("pages-appearance-advanced-{suffix}"));
    harness.update(|p, _, _| {
        p.settings_advanced.clear();
        p.settings_scroll.set_offset(point(px(0.), px(0.)));
    });

    open(harness, SettingsTab::Editor);
    harness.capture(&format!("pages-editor-{suffix}"));

    open(harness, SettingsTab::Keyboard);
    harness.update(|p, _, _| p.updates = sheet::update_offer());
    harness.capture(&format!("pages-foot-update-{suffix}"));
    harness.update(|p, _, _| p.updates = Default::default());

    open(harness, SettingsTab::NewThreads);
    harness.update(|p, _, cx| {
        p.host.connection.connected = false;
        cx.notify();
    });
    harness.capture(&format!("pages-disconnected-{suffix}"));
    harness.update(|p, window, cx| p.show_settings(false, window, cx));
    harness.connect(repository, false);
    harness.update(|p, _, _| p.settings_tab = SettingsTab::default());
}

/// Only the Settings page scenes, for reviewing their layout quickly.
#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn settings_pages_snapshots() {
    if !isolated("settings_pages::settings_pages_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-pages-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = settings_harness(&repo, Some(&output), width, height);
        walk(&mut h, &repo, suffix);
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn there_are_six_pages_in_order() {
    let tabs: Vec<_> = SettingsTab::ALL.map(SettingsTab::label).into();
    assert_eq!(
        tabs,
        [
            "New threads",
            "Providers",
            "Machines",
            "Keyboard",
            "Editor",
            "Appearance"
        ]
    );
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_connection_line_shows_only_when_not_connected() {
    if !isolated("settings_pages::the_connection_line_shows_only_when_not_connected") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-line-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 900., 600.);
    h.connect(&repo, false);
    modern_host(&mut h);
    open(&mut h, SettingsTab::NewThreads);
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("settings-connected");
    let tabs = labels(&frame, Role::Tab);
    assert_eq!(
        tabs,
        [
            "New threads",
            "Providers",
            "Machines",
            "Keyboard",
            "Editor",
            "Appearance"
        ]
    );
    assert!(!says(&frame, "connected ·"), "no green line");
    assert!(!has_button(&frame, "Reconnect"));
    assert!(!has_button(&frame, "Setup and recovery guide"));
    // The protocol is in the foot line, with the build.
    assert!(says(&frame, "· protocol 6"));
    assert!(has_button(&frame, "Third-party notices"));
    assert!(has_button(&frame, "Check for Updates"));
    // An idle update check says nothing.
    assert!(!says(&frame, "No newer"));

    h.update(|p, _, cx| {
        p.host.connection.connected = false;
        cx.notify();
    });
    let down = h.draw_a11y();
    down.assert_no_duplicates("settings-disconnected");
    assert!(says(&down, "disconnected"));
    assert!(has_button(&down, "Reconnect"));
    assert!(has_button(&down, "Setup and recovery guide"));
    assert!(!says(&down, "protocol"), "the foot has no protocol to give");

    // Not through `update`, which waits for a connection attempt to end.
    h.window
        .update(&mut h.cx, |p, _, cx| {
            p.host.connection.connecting = true;
            cx.notify();
        })
        .unwrap();
    let connecting = h.draw_a11y();
    assert!(says(&connecting, "Connecting to"));
    assert!(has_button(&connecting, "Reconnect"));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_foot_line_is_the_same_on_every_page_and_reports_updates() {
    if !isolated("settings_pages::the_foot_line_is_the_same_on_every_page_and_reports_updates") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-foot-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 900., 600.);
    h.connect(&repo, false);
    modern_host(&mut h);
    open(&mut h, SettingsTab::NewThreads);
    let foot_bounds = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .find(|node| node.path.contains("about-desktop-version"))
            .map(|node| node.bounds)
            .expect("the foot line")
    };
    let first = foot_bounds(&mut h);
    for tab in SettingsTab::ALL {
        h.update(|p, _, _| p.settings_tab = tab);
        assert_eq!(foot_bounds(&mut h), first, "{}", tab.label());
    }

    h.update(|p, _, _| p.updates = super::super::update::UpdateState::Current);
    let current = h.draw_a11y();
    assert!(says(&current, "No newer signed release"));
    assert!(has_button(&current, "Check for Updates"));

    h.update(|p, _, _| p.updates = sheet::update_offer());
    let offered = h.draw_a11y();
    assert!(says(&offered, "1.2.3 is available") || says(&offered, "Finish or stop"));
    assert!(has_button(&offered, "Install 1.2.3 and Restart"));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn advanced_starts_closed_and_holds_what_moved_under_it() {
    if !isolated("settings_pages::advanced_starts_closed_and_holds_what_moved_under_it") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-adv-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 1380., 2000.);
    h.connect(&repo, false);
    modern_host(&mut h);
    h.update(|p, _, _| {
        p.naming.sync(p.host.connection.epoch);
        p.naming.saved = Some(plait_client::host::thread_naming::Settings::default());
    });

    // New threads: the naming model and an agent's executable.
    open(&mut h, SettingsTab::NewThreads);
    let closed = h.draw_a11y();
    closed.assert_no_duplicates("new-threads-advanced-closed");
    assert!(has_button(&closed, "Advanced"));
    assert!(!has_button_starting(&closed, "Thread naming model"));
    assert!(!has_button_starting(&closed, "Choose the"));
    // What stays outside it.
    assert!(has_button(&closed, "Automatic thread naming: Off"));
    for name in [
        "Default harness for new threads: Pi",
        "Default model for new threads: ",
        "Default thinking for new threads: ",
    ] {
        assert!(has_button_starting(&closed, name), "{name}");
    }
    h.update(|p, _, _| {
        p.settings_advanced.insert(SettingsTab::NewThreads);
    });
    let open_frame = h.draw_a11y();
    open_frame.assert_no_duplicates("new-threads-advanced-open");
    assert!(has_button_starting(&open_frame, "Thread naming model"));
    assert!(has_button(&open_frame, "Choose the Codex executable"));
    assert!(has_button(
        &open_frame,
        "Find Codex on the login shell's PATH"
    ));

    // Closed again every time Settings opens.
    h.update(|p, window, cx| {
        p.show_settings(false, window, cx);
        p.show_settings(true, window, cx);
        assert!(p.settings_advanced.is_empty());
    });

    // Appearance: fonts, code size, folding, and the theme files.
    open(&mut h, SettingsTab::Appearance);
    let closed = h.draw_a11y();
    closed.assert_no_duplicates("appearance-advanced-closed");
    assert!(has_button(&closed, "Advanced"));
    for label in [
        "Interface font: Plex Sans",
        "Code size: 12 pt",
        "Fold earlier turns: On",
        "Fold finished work: On",
        "Open themes folder",
        "Reload",
    ] {
        assert!(!has_button(&closed, label), "{label} is under Advanced");
    }
    // The theme lists and the light or dark choice stay where they were.
    assert!(has_button(&closed, "Light or dark: System"));
    assert!(has_button_starting(&closed, "Light theme: "));
    assert!(has_button_starting(&closed, "Dark theme: "));
    assert!(has_button(&closed, "Turns: Bubbles"));
    // Changed files above the message box is View → Toggle Changed Files.
    assert!(!has_button_starting(
        &closed,
        "Changed files above the message box"
    ));
    h.update(|p, _, _| {
        p.settings_advanced.insert(SettingsTab::Appearance);
    });
    let open_frame = h.draw_a11y();
    open_frame.assert_no_duplicates("appearance-advanced-open");
    for label in [
        "Interface font: Plex Sans",
        "Code size: 12 pt",
        "Fold earlier turns: On",
        "Fold finished work: On",
        "Open themes folder",
        "Reload",
    ] {
        assert!(has_button(&open_frame, label), "{label}");
    }
    assert!(!has_button_starting(
        &open_frame,
        "Changed files above the message box"
    ));

    // Pages with nothing rare have no Advanced.
    for tab in [SettingsTab::Keyboard, SettingsTab::Editor] {
        open(&mut h, tab);
        let frame = h.draw_a11y();
        assert!(!has_button(&frame, "Advanced"), "{}", tab.label());
    }
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn an_agents_state_says_its_version_and_path_to_assistive_technology() {
    if !isolated(
        "settings_pages::an_agents_state_says_its_version_and_path_to_assistive_technology",
    ) {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-agent-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 1380., 1600.);
    h.connect(&repo, false);
    modern_host(&mut h);
    h.update(|p, _, _| {
        let mut list = sample_harnesses("ready", None);
        list.harnesses[1].path = Some("/home/sample/.local/bin/codex".into());
        p.inject_harnesses(Some(list));
    });
    open(&mut h, SettingsTab::NewThreads);
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("agents-in-new-threads");
    assert!(says(
        &frame,
        "Pi is built in. Codex and Claude Code use their own installs and sign-ins."
    ));
    // Nothing on the page repeats the path; the state carries it.
    assert!(!says(&frame, "/home/sample/.local/bin/codex"));
    let state = frame
        .nodes
        .iter()
        .find(|node| node.role == Role::Group && node.label.as_deref() == Some("Codex: Ready"))
        .expect("the Codex state, with a description");
    assert!(
        state
            .description
            .as_deref()
            .is_some_and(|d| d.contains("/home/sample/.local/bin/codex"))
    );
    // No Refresh button; the page checks when Settings opens.
    assert!(!has_button(&frame, "Refresh"));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn linear_and_agent_routes_land_on_the_pages_that_now_hold_them() {
    if !isolated("settings_pages::linear_and_agent_routes_land_on_the_pages_that_now_hold_them") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-routes-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 900., 600.);
    h.connect(&repo, false);
    modern_host(&mut h);
    let machine = h
        .window
        .update(&mut h.cx, |p, _, _| p.machines.active.clone())
        .unwrap();

    // A Linear sign-in route lands on Providers, with the key field open.
    h.update(|p, window, cx| {
        p.linear.account.auth = plait_client::linear_settings::Auth::SignedOut;
        p.open_linear_account(window, cx);
    });
    h.settle();
    h.update(|p, _, _| {
        assert!(p.settings_open);
        assert_eq!(p.settings_tab, SettingsTab::Providers);
        assert!(p.linear.field.is_some());
    });
    let frame = h.draw_a11y();
    assert!(has_button(&frame, "Save key"));
    h.update(|p, window, cx| p.show_settings(false, window, cx));

    // The agent routes land on New threads.
    for command in [
        super::super::commands::Command::HarnessSettings,
        super::super::commands::Command::SetUpHarness(HarnessId::Codex),
    ] {
        h.update(|p, window, cx| {
            p.settings_tab = SettingsTab::Keyboard;
            p.run_command(&machine, command.clone(), None, window, cx);
            assert!(p.settings_open);
            assert_eq!(p.settings_tab, SettingsTab::NewThreads);
            p.show_settings(false, window, cx);
        });
    }

    // Provider Settings lands on Providers.
    h.update(|p, window, cx| {
        p.settings_tab = SettingsTab::Keyboard;
        window.dispatch_action(Box::new(super::super::ProviderSettings), cx);
    });
    h.update(|p, _, _| {
        assert!(p.settings_open);
        assert_eq!(p.settings_tab, SettingsTab::Providers);
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_view_item_still_reads_and_writes_hide_changed_files() {
    if !isolated("settings_pages::the_view_item_still_reads_and_writes_hide_changed_files") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-pages-files-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = settings_harness(&repo, None, 900., 600.);
    h.connect(&repo, false);
    let hidden = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, _, _| p.preferences.value.hide_changed_files)
            .unwrap()
    };
    assert!(!hidden(&mut h));
    for expected in [true, false] {
        h.update(|p, window, cx| {
            window.focus(&p.focus, cx);
            window.dispatch_action(Box::new(super::super::ToggleChangedFiles), cx);
        });
        assert_eq!(hidden(&mut h), expected);
    }
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}
