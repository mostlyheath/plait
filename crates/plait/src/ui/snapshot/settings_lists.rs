//! Settings lists: a machine, provider, or shortcut row keeps its main
//! control and a `⋯` button; the rest is in the row's menu.
use super::*;
use plait_client::host::providers::*;

fn open(h: &mut Harness, tab: SettingsTab) {
    h.update(|p, window, cx| {
        p.show_settings(true, window, cx);
        p.settings_tab = tab;
        p.prepare_keyboard(cx);
        p.prepare_providers(cx);
    });
    h.settle();
}

fn provider(id: &str, name: &str, kind: ProviderKind, credential: Credential) -> Provider {
    let sign_in = (kind == ProviderKind::Builtin && id.starts_with("sub")).then(|| SignInMethod {
        name: "Sign in".into(),
        subscription: true,
    });
    let api_key = (kind == ProviderKind::Builtin).then(|| KeyMethod {
        name: "API key".into(),
    });
    Provider {
        id: id.into(),
        name: name.into(),
        kind,
        authenticated: credential != Credential::None,
        credential,
        model_count: 3,
        sign_in,
        api_key,
        endpoint: None,
    }
}

/// `count` providers in use, so each shows without Show more.
pub(super) fn rows(count: usize) -> Vec<Provider> {
    (0..count)
        .map(|n| {
            provider(
                &format!("key{n}"),
                &format!("Sample provider {n}"),
                ProviderKind::Builtin,
                Credential::ApiKey,
            )
        })
        .collect()
}

/// The three kinds of row that have menu actions, then the signed-out one.
fn mixed() -> Vec<Provider> {
    vec![
        provider(
            "subscription",
            "Sample subscription",
            ProviderKind::Builtin,
            Credential::SignIn,
        ),
        provider(
            "home",
            "Home server",
            ProviderKind::Custom,
            Credential::External,
        ),
        provider(
            "keyed",
            "Sample keyed provider",
            ProviderKind::Builtin,
            Credential::ApiKey,
        ),
        provider(
            "subscription-two",
            "Sample sign-in provider",
            ProviderKind::Builtin,
            Credential::None,
        ),
    ]
}

fn set_providers(h: &mut Harness, rows: Vec<Provider>) {
    h.update(|p, _, cx| {
        p.providers.rows = rows;
        p.providers.loaded = true;
        cx.notify();
    });
}

/// Return or Space as a person presses it: down, then up.
pub(super) fn activate(h: &mut Harness, key: &'static str) {
    h.keystroke(key);
    h.pointer(PlatformInput::KeyUp(KeyUpEvent {
        keystroke: Keystroke::parse(key).expect("keystroke"),
    }));
}

pub(super) fn click_label(h: &mut Harness, label: &str) {
    let at = h
        .node(label)
        .unwrap_or_else(|| panic!("{label} is drawn"))
        .center();
    super::settings_modal::click(h, f32::from(at.x), f32::from(at.y));
}

pub(super) fn hover_label(h: &mut Harness, label: &str) {
    let position = h
        .node(label)
        .unwrap_or_else(|| panic!("{label} is drawn"))
        .center();
    h.pointer(PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers: Modifiers::default(),
    }));
    h.draw();
}

impl Harness {
    #[cfg(debug_assertions)]
    pub(super) fn node(&mut self, label: &str) -> Option<Bounds<Pixels>> {
        self.draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.label.as_deref() == Some(label))
            .map(|n| n.bounds)
    }

    #[cfg(not(debug_assertions))]
    pub(super) fn node(&mut self, _: &str) -> Option<Bounds<Pixels>> {
        None
    }
}

/// Every scene here, for the picture run. State is injected.
pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    let scene = |build: &dyn Fn(&mut Harness), name: &str| {
        let mut h = super::settings_pages::settings_harness(repo, out, width, height);
        h.connect(repo, false);
        build(&mut h);
        h.capture(&format!("lists-{name}-{suffix}"));
    };
    let machines = |h: &mut Harness| {
        h.update(|p, _, _| p.preferences.value.machines = Default::default());
        open(h, SettingsTab::Machines);
        super::machines::tinted_machines(h);
        h.draw();
    };
    scene(&machines, "machines");
    scene(
        &|h| {
            machines(h);
            hover_label(h, "Actions for workstation");
        },
        "machines-hover",
    );
    scene(
        &|h| {
            machines(h);
            click_label(h, "Actions for workstation");
        },
        "machines-menu",
    );
    scene(
        &|h| {
            machines(h);
            click_label(h, "Actions for This Mac");
        },
        "machines-menu-local",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            set_providers(h, mixed());
        },
        "providers-short",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            set_providers(h, mixed());
            hover_label(h, "Actions for Home server");
        },
        "providers-hover",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            set_providers(h, mixed());
            click_label(h, "Actions for Home server");
        },
        "providers-menu",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            set_providers(h, mixed());
            click_label(h, "Actions for Sample subscription");
        },
        "providers-menu-sign-out",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            let mut all = rows(9);
            all.extend(mixed());
            set_providers(h, all);
        },
        "providers-long",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Providers);
            h.update(|p, _, _| {
                p.providers.load_failed = true;
                p.providers.note = Some("The host did not answer. Try again.".into());
            });
        },
        "providers-failed",
    );
    scene(&|h| open(h, SettingsTab::Keyboard), "keyboard");
    // Bring the row into view before pointing at it in a short window.
    let find_new_thread = |h: &mut Harness| {
        open(h, SettingsTab::Keyboard);
        h.update(|p, _, cx| {
            p.keyboard
                .search
                .clone()
                .expect("shortcut search")
                .update(cx, |field, cx| field.set_text("New Thread", cx));
        });
    };
    scene(
        &|h| {
            find_new_thread(h);
            hover_label(h, "Actions for New Thread");
        },
        "keyboard-hover",
    );
    scene(
        &|h| {
            find_new_thread(h);
            h.update(|p, _, cx| {
                p.preferences
                    .value
                    .keymap
                    .insert("thread.new".into(), "ctrl-shift-j".into());
                super::super::actions::install(cx, &p.preferences.value.keymap);
            });
            click_label(h, "Actions for New Thread");
            assert!(h.node("Reset New Thread shortcut").is_some());
        },
        "keyboard-menu",
    );
    scene(
        &|h| {
            open(h, SettingsTab::Keyboard);
            click_label(h, "Actions for all shortcuts");
        },
        "keyboard-search-menu",
    );
}

/// Only these scenes, for reviewing their layout quickly.
#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn settings_lists_snapshots() {
    if !isolated("settings_lists::settings_lists_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-lists-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        walk(&repo, Some(&output), suffix, width, height);
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
fn labels_of(h: &mut Harness, role: Role) -> Vec<String> {
    h.draw_a11y()
        .nodes
        .into_iter()
        .filter(|n| n.role == role)
        .filter_map(|n| n.label)
        .collect()
}

#[cfg(debug_assertions)]
pub(super) fn offered(h: &mut Harness, label: &str) -> bool {
    h.node(label).is_some()
}

/// What a row's `⋯` button changes when it appears: nothing. Every other
/// control and line keeps its bounds when the pointer is over the row.
#[cfg(debug_assertions)]
pub(super) fn assert_button_keeps_its_place(h: &mut Harness, label: &str) {
    let before: Vec<_> = h
        .draw_a11y()
        .nodes
        .into_iter()
        .map(|n| (n.path, n.bounds))
        .collect();
    hover_label(h, label);
    let after: Vec<_> = h
        .draw_a11y()
        .nodes
        .into_iter()
        .map(|n| (n.path, n.bounds))
        .collect();
    assert_eq!(before, after, "hovering the row moved something ({label})");
}

/// Opens the menu with the pointer, closes it with Escape, and opens it again
/// with each activation key: the button must have its focus back.
#[cfg(debug_assertions)]
fn assert_menu_opens_from_the_keyboard(h: &mut Harness, button: &str) {
    click_label(h, button);
    h.update(|p, _, _| assert!(p.navigation.menu.is_some(), "{button} opens by pointer"));
    h.keystroke("escape");
    h.update(|p, _, _| {
        assert!(p.settings_open, "Escape closes only the menu");
        assert!(p.navigation.menu.is_none());
    });
    for key in ["enter", "space"] {
        activate(h, key);
        h.update(|p, _, _| {
            assert!(
                p.navigation.menu.is_some(),
                "{key} opens the menu: focus came back to {button}"
            )
        });
        h.keystroke("escape");
        h.update(|p, _, _| assert!(p.navigation.menu.is_none()));
    }
}

#[cfg(debug_assertions)]
fn harness(repo: &Path, tab: SettingsTab) -> Harness {
    let mut h = super::settings_pages::settings_harness(repo, None, 1380., 860.);
    h.connect(repo, false);
    h.update(|p, _, _| p.preferences.value.machines = Default::default());
    open(&mut h, tab);
    h
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_machine_row_has_its_menu_and_no_use_button() {
    if !isolated("settings_lists::a_machine_row_has_its_menu_and_no_use_button") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-lists-machines-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Machines);
    let id = super::machines::workstation(&mut h);
    h.draw();
    for gone in [
        "Use workstation",
        "Rename workstation…",
        "Edit the connection to workstation…",
        "Remove workstation…",
        "Use This Mac",
    ] {
        assert!(!offered(&mut h, gone), "{gone} is not on the row");
    }
    let local = h.node("Actions for This Mac").expect("local machine row");
    let remote = h
        .node("Actions for workstation")
        .expect("remote machine row");
    assert_eq!(local.center().x, remote.center().x);
    assert!(remote.center().y - local.center().y >= px(52.));
    assert_button_keeps_its_place(&mut h, "Actions for workstation");

    // The menu holds each action and the tints; this Mac is not renamed or removed.
    click_label(&mut h, "Actions for workstation");
    for item in [
        "Rename workstation…",
        "Edit the connection to workstation…",
        "Remove workstation…",
        "Tint for workstation: None, current",
        "Tint for workstation: Teal",
    ] {
        assert!(offered(&mut h, item), "{item}");
    }
    h.keystroke("escape");
    click_label(&mut h, "Actions for This Mac");
    assert!(!offered(&mut h, "Rename This Mac…"));
    assert!(offered(&mut h, "Tint for This Mac: Teal"));
    h.keystroke("escape");
    assert_menu_opens_from_the_keyboard(&mut h, "Actions for workstation");

    // Rename by the keyboard: first entry, Enter.
    activate(&mut h, "enter");
    activate(&mut h, "enter");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert_eq!(p.machines.rename.as_ref().map(|r| &r.id), Some(&id));
        p.machines.rename = None;
    });
    // Remove… still asks first.
    click_label(&mut h, "Actions for workstation");
    click_label(&mut h, "Remove workstation…");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert_eq!(p.machines.confirm_remove.as_ref(), Some(&id));
        assert!(p.preferences.value.machines.get(&id).is_some());
        p.machines.confirm_remove = None;
    });
    assert!(offered(&mut h, "Actions for workstation"));

    // A switch in progress holds Rename, Edit and Remove, as their buttons were held.
    h.update(|p, _, _| p.machines.connecting = Some(id.clone()));
    click_label(&mut h, "Actions for workstation");
    click_label(&mut h, "Remove workstation…");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_some(), "a held entry does nothing");
        assert!(p.machines.confirm_remove.is_none());
        p.machines.connecting = None;
    });
    h.keystroke("escape");

    // The tint shows on the row in words.
    click_label(&mut h, "Actions for workstation");
    click_label(&mut h, "Tint for workstation: Teal");
    let frame = h.draw_a11y();
    assert!(frame.nodes.iter().any(|n| {
        n.path.contains("machine-address")
            && n.value.as_deref().is_some_and(|v| v.contains("Teal tint"))
    }));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// The machine menu at the top of the sidebar offers every saved machine in
/// every state `Use` had a button for, so the button is not the only route.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_machine_menu_offers_every_machine_in_every_state() {
    if !isolated("settings_lists::the_machine_menu_offers_every_machine_in_every_state") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-lists-switch-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Machines);
    let id = super::machines::workstation(&mut h);
    h.update(|p, window, cx| {
        p.show_settings(false, window, cx);
        p.open_machine_picker(window, cx);
    });
    let rows = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .filter(|n| n.path.contains("machine-use-"))
            .count()
    };
    assert_eq!(rows(&mut h), 2, "connected, not yet connected");
    // Connecting to one machine: both are still listed.
    h.update(|p, _, _| p.machines.connecting = Some(id.clone()));
    assert_eq!(rows(&mut h), 2);
    // A failed switch: the machine stays, with Retry.
    h.update(|p, _, _| {
        p.machines.connecting = None;
        p.machines.failed_switch = Some(id.clone());
    });
    assert_eq!(rows(&mut h), 2);
    assert!(offered(&mut h, "Retry"));
    // A disconnected current machine offers Reconnect.
    h.update(|p, _, _| {
        p.machines.failed_switch = None;
        p.host.connection.connected = false;
    });
    assert_eq!(rows(&mut h), 2);
    // Choosing a listed machine starts the switch the button started.
    h.update(|p, window, cx| {
        p.pick_machine(id.clone(), window, cx);
        assert_eq!(p.machines.connecting.as_ref(), Some(&id));
        p.cancel_machine_switch();
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_find_field_follows_the_unfiltered_count() {
    if !isolated("settings_lists::the_find_field_follows_the_unfiltered_count") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-lists-find-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Providers);
    let shown = |h: &mut Harness| offered(h, "Find provider");
    let summaries = |h: &mut Harness| {
        h.draw_a11y()
            .nodes
            .iter()
            .filter(|n| n.path.contains("provider-summary"))
            .count()
    };
    let limit = super::super::settings_providers::FIND_FROM;
    assert_eq!(limit, 8);
    set_providers(&mut h, rows(limit));
    assert!(!shown(&mut h), "{limit} rows are not a long list");
    assert_eq!(summaries(&mut h), limit);
    set_providers(&mut h, rows(limit + 1));
    assert!(shown(&mut h), "{} rows are", limit + 1);

    // Typing narrows the rows and never takes the field away.
    h.update(|p, _, cx| {
        p.providers
            .search
            .clone()
            .unwrap()
            .update(cx, |field, cx| field.set_text("provider 3", cx));
    });
    assert!(shown(&mut h));
    assert_eq!(summaries(&mut h), 1);
    h.update(|p, _, cx| {
        p.providers
            .search
            .clone()
            .unwrap()
            .update(cx, |field, cx| field.set_text("nothing like it", cx));
    });
    assert!(shown(&mut h), "no match keeps the field");
    assert_eq!(summaries(&mut h), 0);

    // A reload that leaves a short list takes the field, and its text, away.
    set_providers(&mut h, rows(limit));
    assert!(!shown(&mut h));
    assert_eq!(summaries(&mut h), limit, "hidden text filters nothing");
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_provider_rows_other_actions_are_in_its_menu() {
    if !isolated("settings_lists::a_provider_rows_other_actions_are_in_its_menu") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-lists-providers-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Providers);
    set_providers(&mut h, mixed());
    // The main control stays on the row.
    assert!(offered(&mut h, "Sign in: Sample sign-in provider"));
    assert!(offered(&mut h, "API key: Sample keyed provider"));
    assert!(offered(&mut h, "API key: Sample subscription"));
    for moved in [
        "Sign out: Sample subscription",
        "Sign out: Sample keyed provider",
        "Edit: Home server",
        "Check: Home server",
        "Remove: Home server",
    ] {
        assert!(!offered(&mut h, moved), "{moved} is in the menu");
    }
    // A row with nothing to move has no menu button.
    assert!(!offered(&mut h, "Actions for Sample sign-in provider"));
    for name in [
        "Sample subscription",
        "Home server",
        "Sample keyed provider",
    ] {
        assert!(offered(&mut h, &format!("Actions for {name}")), "{name}");
    }
    assert_button_keeps_its_place(&mut h, "Actions for Home server");

    click_label(&mut h, "Actions for Home server");
    for item in [
        "Check: Home server",
        "Edit: Home server",
        "Remove: Home server",
    ] {
        assert!(offered(&mut h, item), "{item}");
    }
    h.keystroke("escape");
    click_label(&mut h, "Actions for Sample subscription");
    assert!(offered(&mut h, "Sign out: Sample subscription"));
    h.keystroke("escape");

    assert_menu_opens_from_the_keyboard(&mut h, "Actions for Home server");
    // Tab to the second entry, Edit, and press Enter: the form opens.
    activate(&mut h, "enter");
    h.keystroke("tab");
    activate(&mut h, "enter");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(matches!(
            p.providers.form,
            Some(super::super::settings_providers::Form::Endpoint(_))
        ));
        p.providers.form = None;
    });
    // Remove still asks.
    click_label(&mut h, "Actions for Home server");
    click_label(&mut h, "Remove: Home server");
    h.update(|p, _, _| {
        assert!(matches!(
            p.providers.form,
            Some(super::super::settings_providers::Form::Remove { .. })
        ));
        p.providers.form = None;
    });
    // While the host is busy the entries are held, as the buttons were.
    h.update(|p, _, _| p.providers.busy = true);
    click_label(&mut h, "Actions for Home server");
    click_label(&mut h, "Remove: Home server");
    h.update(|p, _, _| {
        assert!(p.providers.form.is_none());
        assert!(p.navigation.menu.is_some());
        p.providers.busy = false;
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn reload_providers_is_in_the_palette_and_stays_when_the_list_failed() {
    if !isolated(
        "settings_lists::reload_providers_is_in_the_palette_and_stays_when_the_list_failed",
    ) {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-lists-reload-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Providers);
    set_providers(&mut h, mixed());
    assert!(!offered(&mut h, "Reload providers"), "not on a loaded page");
    let in_palette = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, window, cx| {
                p.command_items(window, cx)
                    .iter()
                    .any(|item| item.title.as_ref() == "Reload providers" && item.enabled)
            })
            .unwrap()
    };
    assert!(in_palette(&mut h));
    // The list failed to load: the page offers it again.
    h.update(|p, _, _| {
        p.providers.load_failed = true;
        p.providers.note = Some("The host did not answer.".into());
    });
    assert!(offered(&mut h, "Reload providers"));
    assert!(in_palette(&mut h));
    // An old host cannot reload anything, so neither place offers it.
    h.update(|p, _, _| p.providers.unsupported = true);
    assert!(!offered(&mut h, "Reload providers"));
    assert!(!in_palette(&mut h));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_shortcut_rows_clear_and_reset_are_in_its_menu() {
    use super::super::actions;
    if !isolated("settings_lists::a_shortcut_rows_clear_and_reset_are_in_its_menu") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-lists-keys-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = harness(&repo, SettingsTab::Keyboard);
    // The key control stays; Clear and Reset are not on the row.
    assert!(offered(&mut h, "Actions for New Thread"));
    assert!(!offered(&mut h, "Clear New Thread shortcut"));
    assert!(!offered(&mut h, "Reset New Thread shortcut"));
    assert!(!offered(&mut h, "Reset all shortcuts"));
    assert!(
        labels_of(&mut h, Role::Button)
            .iter()
            .any(|label| label.starts_with("New Thread: ") && label.ends_with("Record shortcut"))
    );
    assert_button_keeps_its_place(&mut h, "Actions for New Thread");

    // Unchanged: Reset is held, Clear works.
    click_label(&mut h, "Actions for New Thread");
    click_label(&mut h, "Reset New Thread shortcut");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_some(), "Reset is held while unchanged");
        assert!(p.preferences.value.keymap.is_empty());
    });
    click_label(&mut h, "Clear New Thread shortcut");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(p.preferences.value.keymap.contains_key("thread.new"));
    });
    // Changed: Reset puts it back.
    click_label(&mut h, "Actions for New Thread");
    click_label(&mut h, "Reset New Thread shortcut");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(!p.preferences.value.keymap.contains_key("thread.new"));
    });

    // A shortcut that keeps focus reachable cannot be cleared.
    let required = actions::shortcuts()
        .iter()
        .find(|row| row.actions.iter().any(|action| action.required()))
        .map(|row| row.title().to_owned())
        .expect("a required shortcut");
    h.update(|p, _, cx| {
        p.keyboard
            .search
            .clone()
            .unwrap()
            .update(cx, |field, cx| field.set_text(&required, cx))
    });
    click_label(&mut h, &format!("Actions for {required}"));
    click_label(&mut h, &format!("Clear {required} shortcut"));
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_some(), "Clear is held");
        assert!(p.preferences.value.keymap.is_empty());
    });
    h.keystroke("escape");

    h.update(|p, _, cx| {
        p.keyboard
            .search
            .clone()
            .unwrap()
            .update(cx, |field, cx| field.set_text("", cx))
    });
    assert_menu_opens_from_the_keyboard(&mut h, "Actions for New Thread");

    // Reset all is beside the search field.
    h.update(|p, _, cx| {
        p.preferences
            .value
            .keymap
            .insert("thread.new".into(), "ctrl-shift-j".into());
        p.preferences
            .value
            .keymap
            .insert("unknown.action".into(), "ctrl-j".into());
        cx.notify();
    });
    click_label(&mut h, "Actions for all shortcuts");
    activate(&mut h, "enter");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        // Entries of another app version stay.
        assert_eq!(p.preferences.value.keymap.len(), 1);
        assert!(p.preferences.value.keymap.contains_key("unknown.action"));
    });
    assert_menu_opens_from_the_keyboard(&mut h, "Actions for all shortcuts");
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}
