use super::*;
use plait_client::update::{Manifest, Offer, Version};

/// Use the sidebar fixture's mixed thread states so its attention count is visible.
pub(super) fn walk(h: &mut Harness, suffix: &str) {
    // Keep the captures independent of the workstation and scratch path.
    let (machine, panel_open) = h
        .window
        .update(&mut h.cx, |p, _, _| {
            (
                std::mem::replace(&mut p.state.projects[0].machines[0].name, "studio".into()),
                p.tabs
                    .model
                    .panel_mut()
                    .map(|panel| std::mem::take(&mut panel.open)),
            )
        })
        .unwrap();
    h.update(|p, _, _| {
        assert_eq!(p.active_project().machines[0].name, "studio");
        assert!(
            !p.panel_is_open(),
            "sheet captures show the conversation with the panel closed"
        );
    });
    capture_both(h, &format!("sheet-{suffix}"));
    h.update(|p, window, _| {
        let body = p.workspace.sheet_body;
        let rail = p.panel_width(crate::ui::panels::Panel::Sidebar);
        assert!(body.left() >= px(rail));
        assert!(body.right() <= window.viewport_size().width - px(8.));
        assert!(body.bottom() <= window.viewport_size().height - px(8.));
    });
    h.update(|p, _, _| p.sidebar = false);
    capture_both(h, &format!("sheet-hidden-{suffix}"));
    h.update(|p, window, _| {
        let body = p.workspace.sheet_body;
        assert_eq!(body.left(), px(0.));
        assert_eq!(body.right(), window.viewport_size().width);
    });
    #[cfg(debug_assertions)]
    assert!(
        !h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.path.contains("machine-switcher"))
    );

    h.update(|p, _, _| p.sidebar = true);
    foot(h, suffix, "connected", "Connected");
    h.update(|p, _, _| p.navigation.menu = Some("machines".into()));
    capture_both(h, &format!("sidebar-machine-menu-{suffix}"));
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.has_node(Role::Button, |n| n.label.as_deref()
            == Some("Manage machines…")));
        // The menu opens under the switcher, inside the window.
        let switcher = frame
            .nodes
            .iter()
            .find(|n| n.path.ends_with("machine-switcher"))
            .expect("the switcher is drawn")
            .bounds;
        let inside: Vec<_> = frame
            .nodes
            .iter()
            .filter(|n| n.path.contains("sidebar-machines-menu"))
            .map(|n| n.bounds)
            .collect();
        assert!(!inside.is_empty(), "the menu's rows are drawn");
        let window = h
            .window
            .update(&mut h.cx, |_, window, _| window.viewport_size())
            .unwrap();
        for part in inside {
            assert!(
                part.top() >= switcher.bottom(),
                "{part:?} under {switcher:?}"
            );
            assert!(part.bottom() <= window.height && part.right() <= window.width);
        }
    }

    h.update(|p, _, _| {
        p.navigation.menu = None;
        p.machines.connecting = Some(p.machines.active.clone());
    });
    foot(h, suffix, "connecting", "Connecting…");
    h.update(|p, _, _| {
        p.machines.connecting = None;
        p.host.connection.connected = false;
    });
    foot(h, suffix, "offline", "Offline");
    picker_scene(h, suffix);
    h.update(|p, _, _| {
        p.host.connection.connected = true;
        p.updates = update_offer();
    });
    foot(h, suffix, "update", "Connected");
    h.update(move |p, _, _| {
        p.updates = Default::default();
        p.state.projects[0].machines[0].name = machine;
        if let (Some(panel), Some(open)) = (p.tabs.model.panel_mut(), panel_open) {
            panel.open = open;
        }
    });
}

fn picker_scene(h: &mut Harness, suffix: &str) {
    let saved = h
        .window
        .update(&mut h.cx, |p, _, _| p.preferences.value.machines.clone())
        .unwrap();
    h.update(|p, window, cx| {
        use plait_client::{machines::Transport, remote::ssh::SshDestination};
        let target = p
            .preferences
            .value
            .machines
            .add(
                "Studio",
                Transport::Ssh {
                    destination: SshDestination::new("dev@studio").unwrap(),
                    port: None,
                    store: None,
                },
            )
            .unwrap();
        p.preferences
            .value
            .machines
            .add(
                "Build host",
                Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.machines.failed_switch = Some(target.clone());
        p.machines.failed_reason =
            Some("ssh: connect to host studio port 22: Connection refused".into());
        p.open_machine_picker(window, cx);
        // One row open to its details, as a press on its chevron leaves it.
        p.machines.details = Some(target);
    });
    capture_both(h, &format!("machine-picker-offline-failed-{suffix}"));
    h.update(move |p, _, _| {
        p.preferences.value.machines = saved;
        p.navigation.menu = None;
        p.machines.failed_switch = None;
        p.machines.failed_reason = None;
        p.machines.details = None;
    });
}

#[core::prelude::v1::test]
#[ignore = "renders the machine picker"]
fn render_machine_picker() {
    if !isolated("sheet::render_machine_picker") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").unwrap());
    let scratch = std::env::temp_dir().join(format!("picker-scene-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (suffix, width, height) in [("wide", 1440., 900.), ("narrow", 680., 620.)] {
        let mut h = Harness::with_host(&repo, Some(&output), width, height, None);
        h.connect(&repo, false);
        h.update(|p, _, _| {
            p.host.connection.connected = false;
        });
        picker_scene(&mut h, suffix);
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// One state of the sidebar's two machine places: the switcher at the top
/// and the foot, which holds only `Update` and Settings.
fn foot(h: &mut Harness, suffix: &str, name: &str, _state: &str) {
    if name == "update" {
        h.capture(&format!("sidebar-foot-update-{suffix}"));
    } else {
        capture_both(h, &format!("sidebar-machine-{name}-{suffix}"));
        if suffix == "narrow" {
            switcher_at_236(h, name);
        }
    }
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        let button =
            |label: &str| frame.has_node(Role::Button, |n| n.label.as_deref() == Some(label));
        assert!(button("Needs you, 4"));
        assert!(button("Settings…"));
        assert_eq!(
            button("Update available. Open Settings to install."),
            name == "update"
        );
        let part = |id: &str| {
            frame
                .nodes
                .iter()
                .find(|n| n.path.ends_with(id) && n.role == Role::Button)
                .unwrap_or_else(|| panic!("{id} is drawn"))
        };
        let machine = part("machine-switcher");
        assert!(
            machine
                .label
                .as_deref()
                .unwrap()
                .ends_with(&format!(" · {_state}. Switch machine…"))
        );
        // The switcher is one row, 30 high, above `New thread`; Settings
        // stays in the foot, under everything else.
        let (new_thread, settings) = (part("new-local-thread"), part("settings"));
        assert_eq!(machine.bounds.size.height, px(30.));
        assert!(machine.bounds.top() >= px(44.));
        assert!(machine.bounds.bottom() <= new_thread.bounds.top());
        assert!(settings.bounds.top() > new_thread.bounds.bottom());
        assert_eq!(machine.bounds.left(), new_thread.bounds.left());
        assert_eq!(machine.bounds.right(), new_thread.bounds.right());
    }
}

/// The switcher at the sidebar's narrow default, where the hint shortens
/// before the name does.
fn switcher_at_236(h: &mut Harness, name: &str) {
    let saved = h
        .window
        .update(&mut h.cx, |p, _, _| {
            p.preferences.value.sidebar_width.replace(236)
        })
        .unwrap();
    capture_both(h, &format!("sidebar-machine-{name}-236"));
    #[cfg(debug_assertions)]
    {
        let switcher = h
            .draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.path.ends_with("machine-switcher"))
            .expect("the switcher is drawn")
            .bounds;
        assert_eq!(switcher.size.width, px(220.));
        assert_eq!(switcher.size.height, px(30.));
    }
    h.update(move |p, _, _| p.preferences.value.sidebar_width = saved);
}

pub(super) fn update_offer() -> super::super::update::UpdateState {
    super::super::update::UpdateState::Available(Arc::new(Offer {
        version: Version::parse("1.2.3").unwrap(),
        manifest: Manifest {
            schema_version: 1,
            version: "1.2.3".into(),
            tag: "v1.2.3".into(),
            revision: "scene".into(),
            host_build_id: "scene".into(),
            artifacts: Default::default(),
        },
    }))
}

/// Whether the machine menu's search field has keyboard focus, or, with few
/// machines and so no field, the menu itself does.
fn search_focused(p: &super::super::Plait, window: &Window, cx: &App) -> bool {
    match &p.machines.search {
        Some(field) => field.focus_handle(cx).is_focused(window),
        None => p.machine_menu_focus.is_focused(window),
    }
}

fn picker_harness(test: &str) -> Option<(Harness, PathBuf)> {
    if !isolated(test) {
        return None;
    }
    let scratch = std::env::temp_dir().join(format!("plait-picker-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    h.connect(&repo, false);
    Some((h, scratch))
}

/// The menu says what each saved machine is doing: this window's from its
/// own connection, the others from the links, and one that is off as such.
#[core::prelude::v1::test]
fn the_machine_menu_says_what_every_machine_is_doing() {
    use plait_client::{
        machine_links::{Counts, Reading},
        machines::Transport,
        remote::ssh::SshDestination,
    };
    if !isolated("sheet::the_machine_menu_says_what_every_machine_is_doing") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-menu-links-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = Harness::with_host(&repo, output.as_deref(), width, height, None);
        h.connect(&repo, false);
        h.update(|p, _, cx| {
            // Keep the captures independent of the workstation.
            p.state.projects[0].machines[0].name = "laptop".into();
            let machines = &mut p.preferences.value.machines;
            *machines = Default::default();
            for (name, transport) in [
                (
                    "studio",
                    Transport::Ssh {
                        destination: SshDestination::new("dev@studio").unwrap(),
                        port: None,
                        store: None,
                    },
                ),
                (
                    "build",
                    Transport::Tailnet {
                        host: "build".into(),
                        port: 7744,
                    },
                ),
            ] {
                machines.add(name, transport).unwrap();
            }
            // No link runs before launch is over, and none to this window's machine.
            p.sync_machine_links(cx);
            assert!(p.machines.links.is_empty());
            p.machines.links_allowed = true;
            p.machines.test_link = Some(std::sync::Arc::new(|transport| match transport {
                Transport::Ssh { .. } => Ok(Reading {
                    counts: Counts {
                        working: 2,
                        need_you: 1,
                        automations: Some(3),
                    },
                    host_version: Some("0.1.0".into()),
                }
                .into()),
                _ => Err("No answer.".into()),
            }));
            p.sync_machine_links(cx);
            assert!(!p.machines.links.is_empty());
        });
        h.cx.run_until_parked();
        h.update(|p, window, cx| p.open_machine_picker(window, cx));
        capture_both(&mut h, &format!("machine-menu-states-{suffix}"));
        #[cfg(debug_assertions)]
        {
            let frame = h.draw_a11y();
            frame.assert_no_duplicates("machine-menu-states");
            let row = |starts: &str| {
                frame
                    .nodes
                    .iter()
                    .filter(|n| n.path.contains("sidebar-machines-menu"))
                    .filter_map(|n| n.label.clone())
                    .find(|label| label.starts_with(starts))
                    .unwrap_or_else(|| panic!("a row for {starts}"))
            };
            assert!(row("This Mac, ").starts_with("This Mac, This window · "));
            assert_eq!(
                row("studio, "),
                "studio, 2 working · 1 needs you · 3 automations, SSH dev@studio"
            );
            assert_eq!(row("build, "), "build, Not reachable, Tailnet build:7744");
        }
        // Moving the window to `studio` drops its link and starts this Mac's.
        h.update(|p, _, cx| {
            let studio = p.preferences.value.machines.list()[1].id.clone();
            let local = p.preferences.value.machines.list()[0].id.clone();
            p.navigation.menu = None;
            p.machines.active = studio.clone();
            p.sync_machine_links(cx);
            use plait_client::machine_links::Report;
            assert_eq!(p.machines.links.report(&studio), &Report::Checking);
            assert_eq!(p.machines.links.report(&local), &Report::Checking);
            p.machines.active = local;
            p.sync_machine_links(cx);
        });
        h.cx.run_until_parked();
        // Removing a machine forgets what was known about it.
        h.update(|p, _, cx| {
            let build = p.preferences.value.machines.list()[2].id.clone();
            let mut value = p.preferences.value.clone();
            value.machines.remove(&build).unwrap();
            p.set_preferences(value, crate::ui::jump::PreferenceGroup::Machines, cx);
            use plait_client::machine_links::Report;
            assert_eq!(p.machines.links.report(&build), &Report::Checking);
            assert!(matches!(
                p.machines
                    .links
                    .report(&p.preferences.value.machines.list()[1].id),
                Report::Reachable(_)
            ));
            p.preferences.value.machines = Default::default();
        });
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// A switch that failed says why under its own machine, with Retry and Edit
/// connection; and a row opens to how its machine is reached and what can
/// be done with it.
#[core::prelude::v1::test]
fn a_failed_switch_stays_on_its_row_and_a_row_opens_to_its_details() {
    use super::super::machine_picker::Choice;
    use plait_client::{machines::Transport, remote::ssh::SshDestination};
    let Some((mut h, scratch)) =
        picker_harness("sheet::a_failed_switch_stays_on_its_row_and_a_row_opens_to_its_details")
    else {
        return;
    };
    h.update(|p, window, cx| {
        let machines = &mut p.preferences.value.machines;
        *machines = Default::default();
        let studio = machines
            .add(
                "studio",
                Transport::Ssh {
                    destination: SshDestination::new("dev@studio").unwrap(),
                    port: None,
                    store: None,
                },
            )
            .unwrap();
        machines
            .add(
                "build",
                Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.machines.failed_switch = Some(studio);
        p.machines.failed_reason = Some("ssh: Connection refused".into());
        p.open_machine_picker(window, cx);
    });
    h.draw();
    let id = |h: &mut Harness, slot: usize| {
        h.window
            .update(&mut h.cx, |p, _, _| {
                p.preferences.value.machines.list()[slot].id.clone()
            })
            .unwrap()
    };
    let (local, studio, build) = (id(&mut h, 0), id(&mut h, 1), id(&mut h, 2));

    // The arrows pass through the failed machine's two ways on, in place.
    let mut walked = vec![];
    for _ in 0..8 {
        h.keystroke("down");
        walked.push(
            h.window
                .update(&mut h.cx, |p, _, _| p.machines.cursor.clone().unwrap())
                .unwrap(),
        );
    }
    assert_eq!(
        walked,
        [
            Choice::Machine(studio.clone()),
            Choice::Retry,
            Choice::Settings,
            Choice::Machine(build.clone()),
            Choice::AllMachines,
            Choice::WindowMachine,
            Choice::Add,
            Choice::Manage,
        ]
    );
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("machine-menu-failed");
        let top = |role: Role, label: &str| {
            frame
                .nodes
                .iter()
                .find(|n| {
                    n.role == role && n.label.as_deref().is_some_and(|l| l.starts_with(label))
                })
                .unwrap_or_else(|| panic!("{label} is drawn"))
                .bounds
                .top()
        };
        let failed = top(Role::Alert, "Could not switch. ssh: Connection refused");
        assert!(top(Role::Button, "studio, ") < failed);
        assert!(failed < top(Role::Button, "Retry"));
        assert!(top(Role::Button, "Edit connection…") < top(Role::Button, "build, "));

        // A row's chevron opens its details; another's closes the first.
        let press = |h: &mut Harness, label: &str| {
            let at = h
                .draw_a11y()
                .nodes
                .into_iter()
                .find(|n| n.role == Role::Button && n.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label} is offered"))
                .bounds
                .center();
            super::settings_modal::click(h, f32::from(at.x), f32::from(at.y));
        };
        let offered = |h: &mut Harness, label: &str| {
            h.draw_a11y()
                .has_node(Role::Button, |n| n.label.as_deref() == Some(label))
        };
        let said = |h: &mut Harness, text: &str| {
            h.draw_a11y().nodes.iter().any(|n| {
                n.path.contains("machine-details-reach") && n.value.as_deref() == Some(text)
            })
        };
        press(&mut h, "Details for build");
        h.update(|p, _, _| {
            assert_eq!(p.machines.details, Some(build.clone()));
            assert_eq!(p.navigation.menu.as_deref(), Some("machines"));
        });
        // The scene's machines have no link, so nothing is said of a version.
        assert!(said(&mut h, "Tailnet builder:7744"));
        for action in [
            "Rename build…",
            "Edit the connection to build…",
            "Remove build…",
        ] {
            assert!(offered(&mut h, action), "{action}");
        }
        assert!(!offered(&mut h, "Check for host update"));
        press(&mut h, "Details for This Mac");
        h.update(|p, _, _| assert_eq!(p.machines.details, Some(local.clone())));
        assert!(said(&mut h, "The host on this Mac"));
        assert!(!offered(&mut h, "Rename build…"));
        assert!(!offered(&mut h, "Rename This Mac…"));
        press(&mut h, "Details for This Mac");
        h.update(|p, _, _| assert_eq!(p.machines.details, None));

        // Remove… closes the menu and asks in Settings before forgetting.
        press(&mut h, "Details for build");
        press(&mut h, "Remove build…");
        h.update(|p, window, cx| {
            assert!(p.navigation.menu.is_none() && p.settings_open);
            assert_eq!(p.settings_tab, SettingsTab::Machines);
            assert_eq!(p.machines.confirm_remove, Some(build.clone()));
            assert_eq!(p.preferences.value.machines.list().len(), 3);
            p.machines.confirm_remove = None;
            p.show_settings(false, window, cx);
            p.open_machine_picker(window, cx);
            // Reopened, every row is closed again.
            assert_eq!(p.machines.details, None);
        });
        h.draw();
        press(&mut h, "Details for build");
        press(&mut h, "Edit the connection to build…");
        h.update(|p, window, cx| {
            assert!(p.navigation.menu.is_none());
            assert!(p.machines.add.is_some(), "the connection sheet is open");
            p.close_add_machine(window, cx);
        });
    }
    // Edit connection on the failed row opens the sheet for that machine.
    h.update(|p, window, cx| {
        p.open_machine_picker(window, cx);
        p.activate_choice(Choice::Settings, window, cx);
        assert!(p.navigation.menu.is_none());
        assert!(p.machines.add.is_some(), "the connection sheet is open");
        p.close_add_machine(window, cx);
        p.preferences.value.machines = Default::default();
        p.machines.failed_switch = None;
        p.machines.failed_reason = None;
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Typing in the menu filters its machines by name or address; the
/// highlight follows the filter, and Escape hands focus back to the control.
#[core::prelude::v1::test]
fn typing_in_the_machine_menu_filters_it() {
    use super::super::machine_picker::Choice;
    use plait_client::{machines::Transport, remote::ssh::SshDestination};
    let Some((mut h, scratch)) = picker_harness("sheet::typing_in_the_machine_menu_filters_it")
    else {
        return;
    };
    h.update(|p, window, cx| {
        let machines = &mut p.preferences.value.machines;
        *machines = Default::default();
        machines
            .add(
                "studio",
                Transport::Ssh {
                    destination: SshDestination::new("dev@studio").unwrap(),
                    port: None,
                    store: None,
                },
            )
            .unwrap();
        machines
            .add(
                "build",
                Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
        // Nine machines in all: one more than the menu's field needs.
        for n in 1..=6 {
            machines
                .add(
                    format!("spare {n}"),
                    Transport::Tailnet {
                        host: format!("spare-{n}"),
                        port: 7744,
                    },
                )
                .unwrap();
        }
        p.open_machine_picker(window, cx);
    });
    h.draw();
    let id = |h: &mut Harness, slot: usize| {
        h.window
            .update(&mut h.cx, |p, _, _| {
                p.preferences.value.machines.list()[slot].id.clone()
            })
            .unwrap()
    };
    let (local, studio, build) = (id(&mut h, 0), id(&mut h, 1), id(&mut h, 2));
    let type_in = |h: &mut Harness, text: &'static str| {
        h.update(|p, _, cx| {
            let field = p
                .machines
                .search
                .clone()
                .expect("the menu has a search field");
            field.update(cx, |field, cx| field.set_text(text, cx));
        });
        h.draw();
    };
    #[cfg(debug_assertions)]
    let rows = |h: &mut Harness| -> Vec<String> {
        h.draw_a11y()
            .nodes
            .iter()
            .filter(|n| n.path.contains("machine-use-"))
            .filter_map(|n| n.label.as_ref())
            .filter_map(|label| label.split(',').next().map(str::to_owned))
            .collect()
    };
    h.update(|p, w, cx| {
        assert!(search_focused(p, w, cx));
        assert_eq!(p.machines.cursor, Some(Choice::Machine(local.clone())));
    });
    #[cfg(debug_assertions)]
    {
        assert_eq!(rows(&mut h).len(), 9);
        assert_eq!(rows(&mut h)[..3], ["This Mac", "studio", "build"]);
        assert!(
            h.draw_a11y()
                .has_node(Role::SearchInput, |n| n.label.as_deref()
                    == Some("Find a machine"))
        );
    }

    // By name, in any case; the highlight moves to the first machine kept.
    type_in(&mut h, "BU");
    h.update(|p, _, _| assert_eq!(p.machines.cursor, Some(Choice::Machine(build.clone()))));
    #[cfg(debug_assertions)]
    assert_eq!(rows(&mut h), ["build"]);
    // By address.
    type_in(&mut h, "dev@");
    h.update(|p, _, _| assert_eq!(p.machines.cursor, Some(Choice::Machine(studio.clone()))));
    #[cfg(debug_assertions)]
    assert_eq!(rows(&mut h), ["studio"]);
    // The field keeps focus while arrows reach both sidebar radio items.
    for choice in [Choice::AllMachines, Choice::WindowMachine] {
        h.keystroke("down");
        h.update(|p, w, cx| {
            assert_eq!(p.machines.cursor.as_ref(), Some(&choice));
            assert!(search_focused(p, w, cx));
        });
    }
    h.keystroke("up");
    h.keystroke("enter");
    h.update(|p, _, _| {
        assert!(p.navigation.menu.is_none());
        assert!(p.shows_all_machines());
        assert_eq!(p.machines.active, local);
    });
    h.keystroke("ctrl-m");
    h.draw();

    // Nothing matches: the menu says so and still offers Add machine.
    type_in(&mut h, "nowhere");
    h.update(|p, _, _| assert_eq!(p.machines.cursor, Some(Choice::Add)));
    #[cfg(debug_assertions)]
    {
        assert!(rows(&mut h).is_empty());
        assert!(
            h.draw_a11y()
                .nodes
                .iter()
                .any(|n| { n.value.as_deref() == Some("No machine matches “nowhere”.") })
        );
    }
    h.capture("machine-menu-no-match");
    type_in(&mut h, "");
    h.update(|p, _, _| assert_eq!(p.machines.cursor, Some(Choice::Machine(local.clone()))));
    #[cfg(debug_assertions)]
    assert_eq!(rows(&mut h).len(), 9);

    // Escape closes the menu and hands focus back to the control. The next
    // time it opens, the field is empty again.
    type_in(&mut h, "stu");
    h.keystroke("escape");
    h.update(|p, w, _| {
        assert!(p.navigation.menu.is_none());
        assert!(p.machine_trigger.is_focused(w));
        assert!(p.machines.search.is_none());
    });
    h.keystroke("ctrl-m");
    h.draw();
    h.update(|p, w, cx| {
        assert!(search_focused(p, w, cx));
        assert_eq!(p.machines.search.as_ref().unwrap().read(cx).text(), "");
        assert_eq!(p.machines.cursor, Some(Choice::Machine(local.clone())));
        p.preferences.value.machines = Default::default();
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_focus_and_composer_keys() {
    let Some((mut h, scratch)) = picker_harness("sheet::machine_picker_focus_and_composer_keys")
    else {
        return;
    };
    h.update(|p, w, cx| {
        p.workspace.composers[THREAD].update(cx, |c, cx| {
            c.set_enabled(true, None, cx);
            c.set_busy(true, cx);
            c.set_queue_enabled(true, true, cx);
            c.set_send_blocked(None, cx);
            c.restore_draft("unsent".into(), 1, None, cx);
        });
        p.focus_composer(w, cx);
    });
    for (key, move_focus) in [
        ("escape", false),
        ("enter", false),
        ("escape", true),
        ("enter", true),
    ] {
        h.keystroke("ctrl-m");
        h.draw();
        h.update(|p, w, cx| {
            assert_eq!(p.navigation.menu.as_deref(), Some("machines"));
            // The search field has focus, so typing filters at once.
            assert!(search_focused(p, w, cx));
            let c = p.workspace.composers[THREAD].read(cx);
            assert!(c.can_send() && c.can_stop());
        });
        if move_focus {
            let composer = h
                .window
                .update(&mut h.cx, |p, _, cx| {
                    p.workspace.composers[THREAD].focus_handle(cx)
                })
                .unwrap();
            // Two inputs in one frame: the focus-out listener has not run yet.
            h.cx.update_window(h.window.into(), |_, w, cx| {
                w.focus(&composer, cx);
                assert!(composer.is_focused(w));
                w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
            })
            .unwrap();
        } else {
            h.keystroke(key);
        }
        h.update(|p, w, cx| {
            assert!(p.navigation.menu.is_none());
            // Closed from the keyboard, focus is back on the control; a
            // composer that took focus first keeps it.
            assert_eq!(p.machine_trigger.is_focused(w), !move_focus);
            let c = p.workspace.composers[THREAD].read(cx);
            assert!(!c.hint().contains("again to stop"));
            assert_eq!(c.saved_draft(), ("unsent", 1, &None));
        });
    }
    // Focus-out notifications require an active platform window.
    h.update(|_, w, _| w.activate_window());
    h.draw();
    h.keystroke("ctrl-m");
    h.draw();
    // Tab moves from the field to the rows; the menu stays while it holds focus.
    h.keystroke("tab");
    h.draw();
    h.update(|p, w, cx| {
        assert_eq!(p.navigation.menu.as_deref(), Some("machines"));
        assert!(p.machine_menu_focus.contains_focused(w, cx));
        assert!(!search_focused(p, w, cx));
    });
    h.update(|p, w, cx| p.focus_composer(w, cx));
    h.draw();
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));
    h.keystroke("ctrl-m");
    h.draw();
    h.update(|p, w, cx| p.focus_composer(w, cx));
    h.draw();
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_shortcut_invalidates_remote_folder_and_commands() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_shortcut_invalidates_remote_folder_and_commands")
    else {
        return;
    };
    h.update(|p, w, cx| {
        use plait_client::machines::Transport;
        for name in ["first", "second"] {
            p.preferences
                .value
                .machines
                .add(
                    name,
                    Transport::Tailnet {
                        host: name.into(),
                        port: 7744,
                    },
                )
                .unwrap();
        }
        p.host_local = false;
        p.machines.active = p.preferences.value.machines.list()[1].id.clone();
        p.open_remote_browser(w, cx);
    });
    h.draw();
    h.keystroke("ctrl-3");
    h.update(|p, w, cx| {
        let destination = p.preferences.value.machines.list()[2].id.clone();
        assert_eq!(p.machines.connecting.as_ref(), Some(&destination));
        let origin = p.machines.active.clone();
        p.use_machine_client(p.host_client(), destination, false, w, cx);
        assert!(p.overlay.is_none());
        assert!(p.remote_browser.is_none());
        p.run_command(
            &origin,
            super::super::commands::Command::OpenRemoteProject("/first/only".into()),
            None,
            w,
            cx,
        );
        assert!(!p.lists().opened.contains(&PathBuf::from("/first/only")));

        p.show_settings_for_project("/second/project".into(), w, cx);
        p.use_machine_client(p.host_client(), origin, false, w, cx);
        assert!(!p.settings_open);
        assert!(p.settings_project.is_none());
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_keeps_highlight_when_reconnect_appears() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_keeps_highlight_when_reconnect_appears")
    else {
        return;
    };
    h.update(|p, w, cx| {
        p.preferences
            .value
            .machines
            .add(
                "Builder",
                plait_client::machines::Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.open_machine_picker(w, cx);
    });
    h.draw();
    h.keystroke("down");
    h.update(|p, _, cx| {
        p.host.connection.connected = false;
        cx.notify();
    });
    h.draw();
    h.keystroke("enter");
    h.update(|p, _, _| {
        assert_eq!(
            p.machines.connecting.as_ref(),
            Some(&p.preferences.value.machines.list()[1].id)
        )
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_update_respects_pending_destination() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_update_respects_pending_destination")
    else {
        return;
    };
    h.update(|p, w, cx| {
        use super::super::machine_update::{MachineUpdate, Stage};
        let target = p
            .preferences
            .value
            .machines
            .add(
                "Builder",
                plait_client::machines::Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.use_machine(target.clone(), w, cx);
        assert_eq!(p.machines.connecting.as_ref(), Some(&target));
        let id = p.machines.active.clone();
        p.machines.update = Some(MachineUpdate {
            id: id.clone(),
            name: "Outgoing".into(),
            stage: Stage::Updating,
        });
        p.finish_host_update(
            id,
            Ok(plait_client::remote::install::Updated::Current),
            w,
            cx,
        );
        assert_eq!(p.machines.connecting.as_ref(), Some(&target));
        assert!(matches!(
            p.machines.update.as_ref().unwrap().stage,
            Stage::Current
        ));
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn foot_activation_and_next_thread_shortcut() {
    if !isolated("sheet::foot_activation_and_next_thread_shortcut") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-foot-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    h.connect(&repo, false);
    h.update(|p, _, _| {
        p.updates = update_offer();
        p.host.connection.threads_mut()[1].status = ThreadStatus::AwaitingApproval;
    });

    // Press the machine at the top, then close its menu with Enter. Focus
    // is still on the control, so Enter opens the menu again.
    super::settings_modal::click(&mut h, 60., 59.);
    h.update(|p, w, cx| {
        assert_eq!(p.navigation.menu.as_deref(), Some("machines"));
        assert!(search_focused(p, w, cx));
    });
    let enter = |h: &mut Harness| {
        h.draw();
        h.keystroke("enter");
        h.pointer(PlatformInput::KeyUp(KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        }));
    };
    enter(&mut h);
    h.update(|p, w, _| {
        assert!(p.navigation.menu.is_none());
        assert!(p.machine_trigger.is_focused(w));
    });
    // A second press on the open control closes the menu once.
    super::settings_modal::click(&mut h, 60., 59.);
    h.update(|p, _, _| assert_eq!(p.navigation.menu.as_deref(), Some("machines")));
    super::settings_modal::click(&mut h, 60., 59.);
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));

    // The foot keeps Update and then Settings, in Tab order.
    super::settings_modal::click(&mut h, 20., 577.);
    h.update(|p, _, _| assert!(p.navigation.menu.is_none() && !p.settings_open));
    #[cfg(debug_assertions)]
    {
        let update = h
            .draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.path.contains("sidebar-update") && n.role == Role::Button)
            .expect("sidebar Update button")
            .bounds
            .center();
        super::settings_modal::click(&mut h, f32::from(update.x), f32::from(update.y));
        h.update(|p, _, _| assert!(p.settings_open));
        h.keystroke("escape");
    }

    // Opening from a shortcut routes list keys away from the workspace.
    h.keystroke("ctrl-m");
    h.draw();
    h.keystroke("down");
    h.update(|p, _, _| {
        assert_eq!(
            p.machines.cursor,
            Some(super::super::machine_picker::Choice::Add)
        )
    });
    enter(&mut h);
    h.update(|p, _, _| {
        assert!(!p.settings_open && p.machines.add.is_some());
    });
    h.keystroke("escape");
    h.keystroke("ctrl-m");
    h.draw();
    h.keystroke("escape");
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));
    h.keystroke("ctrl-m");
    h.draw();
    super::settings_modal::click(&mut h, 840., 580.);
    h.update(|p, _, _| assert!(p.navigation.menu.is_none()));
    h.update(|p, _, _| {
        p.preferences
            .value
            .machines
            .add(
                "Builder",
                plait_client::machines::Transport::Tailnet {
                    host: "builder".into(),
                    port: 7744,
                },
            )
            .unwrap();
    });
    h.keystroke("ctrl-2");
    h.update(|p, _, _| {
        assert_eq!(
            p.machines.connecting.as_ref(),
            Some(&p.preferences.value.machines.list()[1].id)
        );
        assert_eq!(p.machines.active, Default::default());
    });
    h.keystroke("ctrl-1");
    h.update(|p, _, _| assert!(p.machines.connecting.is_none()));

    // The window action remains reachable while all foot controls are hidden.
    h.keystroke("cmd-b");
    h.update(|p, _, _| assert!(!p.sidebar));
    h.keystroke("cmd-alt-j");
    h.update(|p, _, _| assert_eq!(p.host.thread.selected.as_deref(), Some("thr_0c44a9d1")));
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn update_button_opens_about_settings_and_closes_machine_menu() {
    if !isolated("sheet::update_button_opens_about_settings_and_closes_machine_menu") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-foot-update-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    h.connect(&repo, false);
    h.update(|p, _, _| {
        p.updates = update_offer();
        p.settings_tab = SettingsTab::NewThreads;
        p.navigation.menu = Some("machines".into());
    });
    #[cfg(debug_assertions)]
    {
        let update = h
            .draw_a11y()
            .nodes
            .into_iter()
            .find(|n| n.path.contains("sidebar-update") && n.role == Role::Button)
            .expect("sidebar Update button")
            .bounds
            .center();
        super::settings_modal::click(&mut h, f32::from(update.x), f32::from(update.y));
        h.update(|p, _, _| {
            assert!(p.settings_open);
            // The foot line holds the update on every page.
            assert_eq!(p.settings_tab, SettingsTab::NewThreads);
            assert!(p.navigation.menu.is_none());
        });
        assert!(h.draw_a11y().has_node(Role::Button, |n| {
            n.label.as_deref() == Some("Third-party notices")
        }));
        assert!(h.draw_a11y().has_node(Role::Button, |n| {
            n.label.as_deref() == Some("Install 1.2.3 and Restart")
        }));
    }
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_preserves_unconfirmed_admission_on_origin() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_preserves_unconfirmed_admission_on_origin")
    else {
        return;
    };
    h.window.update(&mut h.cx, |p,w,cx| {
        let origin = p.machines.active.clone();
        std::sync::Arc::make_mut(p.host.thread.snapshot.as_mut().unwrap()).status = ThreadStatus::Idle;
        p.admission.continuation = p.host.thread.snapshot.as_ref().map(|s| s.id.clone());
        let expected = plait_client::ownership::CheckoutKey {
            host: None,
            root: p.state.repository.path().to_owned(),
            device: 1,
            inode: 2,
        };
        p.state.reopen_checkout(expected.clone());
        p.start_continuation(w,cx);
        let original = p.admission.pending.clone().unwrap();
        assert!(matches!(&original, plait_client::host::admission::Request::CreateAdmittedThread { placement: plait_client::host::admission::Placement::Worktree, source_thread_id: Some(source), .. } if source == THREAD));
        let legacy = serde_json::to_value(&p.admission.direct.as_ref().unwrap().legacy).unwrap();
        let id = p.host.creation.pending_create.clone().unwrap();
        let remote = plait_client::machines::MachineId::new("studio").unwrap();
        p.use_machine_client(p.host_client(),remote,false,w,cx);
        assert!(p.host.creation.pending_create.is_none());
        p.host.connection.connected = true;
        p.retry_create(w,cx);
        assert!(p.admission.pending.is_none());
        let mut other = expected.clone();
        other.root = "/different".into();
        p.state.open_checkout(other.root.clone());
        p.state.reopen_checkout(other.clone());
        p.use_machine_client(p.host_client(),origin,true,w,cx);
        assert_eq!(p.state.checkout_key(), Some(&other));
        p.host.connection.connected = true;
        p.host.creation.checkout = "/different".into();
        p.retry_create(w,cx);
        assert_eq!(p.host.creation.pending_create.as_ref(),Some(&id));
        assert_eq!(p.admission.pending.as_ref(), Some(&original));
        assert_eq!(p.admission.direct.as_ref().unwrap().expected.as_ref(), Some(&expected));
        assert_eq!(serde_json::to_value(&p.admission.direct.as_ref().unwrap().legacy).unwrap(), legacy);
    }).unwrap();
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_retry_completes_confirmed_removal() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_retry_completes_confirmed_removal")
    else {
        return;
    };
    h.update(|p, w, cx| {
        p.preferences.value.machines =
            serde_json::from_str(r#"[{"id":"local2","name":"Home","transport":{"type":"local"}}]"#)
                .unwrap();
        let remote = p
            .preferences
            .value
            .machines
            .add(
                "studio",
                plait_client::machines::Transport::Tailnet {
                    host: "studio".into(),
                    port: 7744,
                },
            )
            .unwrap();
        let local = plait_client::machines::MachineId::new("local2").unwrap();
        p.machines.active = remote.clone();
        p.remove_machine(remote.clone(), w, cx);
        assert_eq!(p.machines.connecting.take(), Some(local.clone()));
        p.machines.failed_switch = Some(local.clone());
        p.activate_choice(super::super::machine_picker::Choice::Retry, w, cx);
        assert_eq!(p.machines.connecting.take(), Some(local.clone()));
        p.finish_machine_switch(p.host_client(), local, true, w, cx);
        assert!(p.preferences.value.machines.get(&remote).is_none());
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_picker_cancelling_restore_saves_this_mac() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_picker_cancelling_restore_saves_this_mac")
    else {
        return;
    };
    h.update(|p, w, cx| {
        let remote = p
            .preferences
            .value
            .machines
            .add(
                "Studio",
                plait_client::machines::Transport::Tailnet {
                    host: "studio".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.preferences.value.selected_machine = remote.clone();
        p.machines.connecting = Some(remote);
        p.pick_machine_number(1, w, cx);
        assert!(p.machines.connecting.is_none());
        assert_eq!(p.preferences.value.selected_machine, p.machines.active);
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn machine_palette_hides_a_displaced_shortcut() {
    let Some((mut h, scratch)) =
        picker_harness("sheet::machine_palette_hides_a_displaced_shortcut")
    else {
        return;
    };
    h.update(|p, w, cx| {
        let remote = p
            .preferences
            .value
            .machines
            .add(
                "Studio",
                plait_client::machines::Transport::Tailnet {
                    host: "studio".into(),
                    port: 7744,
                },
            )
            .unwrap();
        p.preferences
            .value
            .keymap
            .insert("tab.close".into(), "ctrl-2".into());
        super::super::actions::install(cx, &p.preferences.value.keymap);
        let items = p.command_items(w, cx);
        let key = format!("machine:{}", remote.as_str());
        assert!(
            items
                .iter()
                .find(|row| row.key.as_ref() == key)
                .unwrap()
                .hint
                .is_empty()
        );
        assert!(
            !items
                .iter()
                .find(|row| row.key.as_ref() == "action:tab.close")
                .unwrap()
                .hint
                .is_empty()
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}
