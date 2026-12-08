//! Settings → Machines with injected state: no scene starts ssh.
use super::*;
use plait_client::{machines::Transport, remote::ssh::SshDestination};

fn open(h: &mut Harness) {
    h.update(|p, window, cx| {
        p.show_settings(true, window, cx);
        p.settings_tab = SettingsTab::Machines;
    });
    h.settle();
}

/// Adds the workstation machine to preferences and returns its id.
pub(super) fn workstation(h: &mut Harness) -> plait_client::machines::MachineId {
    let mut id = None;
    h.update(|p, _, _| {
        let added = p
            .preferences
            .value
            .machines
            .add(
                "workstation",
                Transport::Ssh {
                    destination: SshDestination::new("you@workstation").unwrap(),
                    port: None,
                    store: None,
                },
            )
            .unwrap();
        id = Some(added);
    });
    id.unwrap()
}

/// Opens the Add machine sheet with `machine` typed, and starts its checks.
fn add_sheet(h: &mut Harness, machine: &'static str) {
    h.update(|p, window, cx| p.open_add_machine(window, cx));
    if machine.is_empty() {
        return;
    }
    h.update(|p, _, cx| {
        let field = p.machines.add.as_ref().unwrap().machine.clone();
        field.update(cx, |field, cx| field.set_text(machine, cx));
    });
    h.update(|p, window, cx| p.check_add_machine(window, cx));
}

/// Gives the open sheet SSH aliases and Tailscale machines to suggest.
fn known_machines(h: &mut Harness) {
    use plait_client::machine_suggestions::{Known, Peer};
    h.update(|p, _, cx| {
        p.machines.add.as_mut().unwrap().known = Known {
            ssh_hosts: vec!["build".into(), "web-build".into()],
            peers: vec![
                Peer {
                    name: "studio".into(),
                    system: "macOS".into(),
                    online: true,
                },
                Peer {
                    name: "nas".into(),
                    system: "Linux".into(),
                    online: false,
                },
            ],
        };
        cx.notify();
    });
}

fn linux_probe(installed: bool) -> plait_client::remote::install::Probe {
    plait_client::remote::install::Probe {
        platform: Some("linux-x86_64".into()),
        system: "Linux x86_64".into(),
        installed,
        downloader: true,
        name: "build.example.net".into(),
    }
}

/// Reports what the machine said when it was reached, as a check would.
fn reached(h: &mut Harness, result: Result<plait_client::machine_add::Reached, &'static str>) {
    h.update(|p, _, cx| {
        let sheet = p.machines.add.as_mut().unwrap();
        let epoch = sheet.flow.epoch();
        sheet.flow.reached(epoch, result.map_err(str::to_owned));
        cx.notify();
    });
}

fn connected(h: &mut Harness) {
    h.update(|p, _, cx| {
        let sheet = p.machines.add.as_mut().unwrap();
        let epoch = sheet.flow.epoch();
        sheet
            .flow
            .connected(epoch, Ok(()), &p.preferences.value.machines);
        p.name_added_machine(cx);
        cx.notify();
    });
}

type Scene = (&'static str, fn(&mut Harness), &'static [&'static str]);

const SSH_AUTH_NOTE: &str = "Could not reach workstation. SSH connection failed: To authenticate, visit:\nhttps://login.example.test/device.";

fn scenes() -> [Scene; 21] {
    use plait_client::machine_add::Reached;
    [
        (
            "machine-add-empty",
            |h| add_sheet(h, ""),
            &[
                "Machine",
                "Connection options",
                "Continue",
                "Cancel",
                "Close",
            ],
        ),
        (
            "machine-add-suggestions",
            |h| {
                add_sheet(h, "");
                known_machines(h);
            },
            &[
                "Suggestions",
                "build, SSH config",
                "web-build, SSH config",
                "studio, Tailscale · macOS · online",
                "nas, Tailscale · Linux · offline",
            ],
        ),
        (
            "machine-add-options",
            |h| {
                add_sheet(h, "");
                h.update(|p, _, cx| {
                    p.machines.add.as_mut().unwrap().options_open = true;
                    cx.notify();
                });
            },
            &[
                "Connect over",
                "SSH",
                "Tailscale directly",
                "SSH port",
                "Plait store on that machine",
            ],
        ),
        (
            "machine-add-reaching",
            |h| add_sheet(h, "you@build"),
            &[
                "Checks",
                "Checking: Reaching you@build over SSH…",
                "Checking…",
            ],
        ),
        (
            "machine-add-refused",
            |h| {
                add_sheet(h, "you@build");
                reached(h, Err("you@build: Permission denied (publickey)."));
            },
            &["Retry"],
        ),
        (
            "machine-add-missing",
            |h| {
                add_sheet(h, "you@build");
                reached(h, Ok(Reached::Ssh(linux_probe(false))));
            },
            &[
                "Passed: you@build answers over SSH · Linux x86_64",
                "Install Plait on you@build",
                "Check again",
            ],
        ),
        (
            "machine-add-installing",
            |h| {
                add_sheet(h, "you@build");
                reached(h, Ok(Reached::Ssh(linux_probe(false))));
                h.update(|p, window, cx| p.install_from_add_machine(window, cx));
            },
            &["Checking…"],
        ),
        (
            "machine-add-ready",
            |h| {
                add_sheet(h, "you@build");
                reached(h, Ok(Reached::Ssh(linux_probe(true))));
                connected(h);
            },
            &[
                "Passed: Plait's host is there",
                "Passed: Connected to Plait's host",
                "Name",
                "Add without switching",
                "Switch to build",
            ],
        ),
        (
            "machine-add-tailnet-refused",
            |h| {
                add_sheet(h, "");
                h.update(|p, _, cx| {
                    let sheet = p.machines.add.as_mut().unwrap();
                    sheet.options_open = true;
                    sheet.via = plait_client::machine_add::Via::Tailnet;
                    let field = sheet.machine.clone();
                    field.update(cx, |field, cx| field.set_text("build", cx));
                });
                h.update(|p, window, cx| p.check_add_machine(window, cx));
                reached(h, Err("Could not connect to tailnet host."));
            },
            &["Tailscale port", "Retry"],
        ),
        (
            "machines-list",
            |h| {
                workstation(h);
            },
            &["Actions for workstation", "Add machine…"],
        ),
        (
            "machines-rename",
            |h| {
                let id = workstation(h);
                h.update(|p, window, cx| p.start_machine_rename(id, window, cx));
            },
            &["Machine name", "Save the name of workstation", "Cancel"],
        ),
        (
            "machine-edit-connection",
            |h| {
                let id = workstation(h);
                h.update(|p, window, cx| p.open_edit_connection(id, window, cx));
                h.update(|p, window, cx| p.check_add_machine(window, cx));
                reached(h, Ok(Reached::Ssh(linux_probe(true))));
                connected(h);
            },
            &[
                "Edit the connection to workstation",
                "Passed: Connected to Plait's host",
                "Save",
                "Cancel",
            ],
        ),
        (
            "machines-connecting",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| p.machines.connecting = Some(id));
            },
            &["Actions for workstation"],
        ),
        (
            "machines-failed",
            |h| {
                workstation(h);
                h.update(|p, _, _| p.machines.note = Some((SSH_AUTH_NOTE.into(), true)));
            },
            &["Actions for workstation", "Copy machine message"],
        ),
        (
            "machines-install",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| {
                    p.machines.note = Some((
                        "Could not reach workstation. sh: 1: exec: /home/you/.local/bin/plait-host: not found".into(),
                        true,
                    ));
                    p.machines.install = Some(super::super::machine_install::MachineInstall {
                        id,
                        name: "workstation".into(),
                        stage: super::super::machine_install::Stage::Missing(
                            plait_client::remote::install::Probe {
                                platform: Some("linux-x86_64".into()),
                                system: "Linux x86_64".into(),
                                installed: false,
                                downloader: true,
                                name: "workstation".into(),
                            },
                        ),
                    });
                });
            },
            &["Install Plait on workstation"],
        ),
        (
            "machines-installing",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| {
                    p.machines.install = Some(super::super::machine_install::MachineInstall {
                        id,
                        name: "workstation".into(),
                        stage: super::super::machine_install::Stage::Installing,
                    });
                });
            },
            &[],
        ),
        (
            "machines-update-available",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| {
                    p.machines.active = id.clone();
                    p.host.connection.connected = true;
                    p.machines.update = Some(super::super::machine_update::MachineUpdate {
                        id,
                        name: "workstation".into(),
                        stage: super::super::machine_update::Stage::Available(
                            "Plait v1 is available for workstation.".into(),
                        ),
                    });
                });
            },
            &["Update host", "Check for host update"],
        ),
        (
            "machines-updating",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| {
                    p.machines.active = id.clone();
                    p.host.connection.connected = true;
                    p.machines.update = Some(super::super::machine_update::MachineUpdate {
                        id,
                        name: "workstation".into(),
                        stage: super::super::machine_update::Stage::Updating,
                    });
                });
            },
            &[],
        ),
        (
            "machines-remove-confirm",
            |h| {
                let id = workstation(h);
                h.update(|p, _, _| p.machines.confirm_remove = Some(id));
            },
            &["Remove workstation", "Cancel"],
        ),
        (
            "machines-tints",
            tinted_machines,
            &[
                "Actions for This Mac",
                "Actions for workstation",
                "Actions for build",
            ],
        ),
        (
            "machines-row-menu",
            |h| {
                tinted_machines(h);
                h.update(|p, window, cx| {
                    p.open_settings_menu(
                        format!(
                            "settings:machine:{}",
                            p.preferences.value.machines.list()[1].id.as_str()
                        ),
                        window,
                        cx,
                    )
                });
            },
            &[
                "Rename workstation…",
                "Edit the connection to workstation…",
                "Remove workstation…",
                "Tint for workstation: None",
                "Tint for workstation: Teal, current",
                "Tint for workstation: Stone",
            ],
        ),
    ]
}

/// Two tinted machines and this Mac with none.
pub(super) fn tinted_machines(h: &mut Harness) {
    use plait_client::machine_tint::Tint;
    let workstation = workstation(h);
    h.update(|p, _, _| {
        let machines = &mut p.preferences.value.machines;
        let build = machines
            .add(
                "build",
                Transport::Tailnet {
                    host: "build".into(),
                    port: 7744,
                },
            )
            .unwrap();
        machines.set_tint(&workstation, Some(Tint::Teal)).unwrap();
        machines.set_tint(&build, Some(Tint::Orange)).unwrap();
    });
}

pub(super) fn walk(repo: &Path, out: Option<&Path>, suffix: &str, width: f32, height: f32) {
    for (name, install, _) in scenes() {
        let mut h = Harness::new(repo, out, width, height);
        h.connect(repo, false);
        open(&mut h);
        install(&mut h);
        h.capture(&format!("{name}-{suffix}"));
    }
}

/// The tallest row menu opens from the last machine row of a short window
/// and still lies wholly inside it.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_row_menu_stays_inside_a_short_window() {
    if !isolated("machines::a_row_menu_stays_inside_a_short_window") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-machine-menu-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    let (width, height) = (900., 600.);
    let mut h = Harness::new(&repo, output.as_deref(), width, height);
    h.connect(&repo, false);
    h.update(|p, _, _| p.preferences.value.machines = Default::default());
    open(&mut h);
    tinted_machines(&mut h);
    h.update(|p, window, cx| {
        let last = p
            .preferences
            .value
            .machines
            .list()
            .last()
            .unwrap()
            .id
            .clone();
        p.open_settings_menu(format!("settings:machine:{}", last.as_str()), window, cx);
    });
    h.update(|p, _, _| p.settings_scroll.scroll_to_bottom());
    h.capture("machines-row-menu-short");
    let frame = h.draw_a11y();
    let items: Vec<_> = frame
        .nodes
        .iter()
        .filter(|n| n.path.contains("settings-menu-item"))
        .collect();
    assert!(items.len() > 4, "the menu is drawn");
    for item in items {
        assert!(
            item.bounds.top() >= px(0.) && item.bounds.bottom() <= px(height),
            "{:?} lies outside the window: {:?}",
            item.label,
            item.bounds
        );
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// A tint is chosen in Settings, saved with its machine, and drawn where
/// the window names that machine. Scenes: Settings and the window, tinted,
/// in both defaults.
#[core::prelude::v1::test]
fn a_tint_is_chosen_in_settings_and_marks_the_window() {
    use plait_client::machine_tint::Tint;
    if !isolated("machines::a_tint_is_chosen_in_settings_and_marks_the_window") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-machine-tint-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = Harness::new(&repo, output.as_deref(), width, height);
        h.connect(&repo, false);
        h.update(|p, _, _| {
            // The first size's choice was saved; each size starts with none.
            p.preferences.value.machines = Default::default();
            assert_eq!(p.machine_tint(), None, "no tint until one is chosen");
            p.state.projects[0].machines[0].name = "studio".into();
        });
        open(&mut h);
        tinted_machines(&mut h);
        capture_both(&mut h, &format!("machines-tints-{suffix}"));

        // Choose a swatch for this Mac by pointer from its row menu, then take it away.
        #[cfg(debug_assertions)]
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
        let local = |p: &super::super::Plait| p.preferences.value.machines.list()[0].tint;
        #[cfg(debug_assertions)]
        {
            press(&mut h, "Actions for This Mac");
            press(&mut h, "Tint for This Mac: Purple");
            h.update(|p, _, _| {
                assert_eq!(local(p), Some(Tint::Purple));
                assert!(p.navigation.menu.is_none(), "choosing closes the menu");
            });
            // The chosen tint is named in words on the row.
            assert!(h.draw_a11y().nodes.iter().any(|n| {
                n.path.contains("machine-address")
                    && n.value
                        .as_deref()
                        .is_some_and(|v| v.contains("Purple tint"))
            }));
            press(&mut h, "Actions for This Mac");
            press(&mut h, "Tint for This Mac: None");
            h.update(|p, _, _| {
                assert_eq!(local(p), None);
                assert_eq!(p.machine_tint(), None);
            });
            press(&mut h, "Actions for This Mac");
            press(&mut h, "Tint for This Mac: Teal");
        }
        h.update(|p, window, cx| {
            let id = p.machines.active.clone();
            p.set_machine_tint(id, Some(Tint::Teal), cx);
            assert_eq!(local(p), Some(Tint::Teal));
            // Another machine's tint never marks this window.
            assert_eq!(
                p.machine_tint(),
                Some(Tint::Teal.color(super::super::theme::colors()))
            );
            p.show_settings(false, window, cx);
        });
        capture_both(&mut h, &format!("machine-tint-teal-{suffix}"));
        h.update(|p, _, cx| {
            let id = p.machines.active.clone();
            p.set_machine_tint(id, Some(Tint::Orange), cx);
        });
        capture_both(&mut h, &format!("machine-tint-orange-{suffix}"));
        #[cfg(debug_assertions)]
        h.draw_a11y()
            .assert_no_duplicates(&format!("machine-tint-{suffix}"));
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Only the Machines scenes, for reviewing their layout quickly.
#[core::prelude::v1::test]
#[ignore = "writes PNG files; set PLAIT_SNAPSHOT_DIR and pass --ignored"]
fn machines_snapshots() {
    if !isolated("machines::machines_snapshots") {
        return;
    }
    let output = PathBuf::from(std::env::var_os("PLAIT_SNAPSHOT_DIR").expect("PLAIT_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&output).unwrap();
    let scratch = std::env::temp_dir().join(format!("plait-machines-shots-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    walk(&repo, Some(&output), "wide", 1380., 860.);
    walk(&repo, Some(&output), "narrow", 900., 600.);
    for (width, height, suffix) in [(1380., 860., "wide"), (900., 600., "narrow")] {
        let mut h = Harness::new(&repo, Some(&output), width, height);
        h.connect(&repo, false);
        h.update(|p, window, cx| {
            p.host_local = false;
            p.show_tab(super::super::Workspace::Changes, window, cx);
        });
        h.capture(&format!("remote-changes-{suffix}"));
        h.update(|p, window, cx| p.open_repository(&super::super::OpenRepository, window, cx));
        h.capture(&format!("remote-path-{suffix}"));
        // A remote machine's own projects, named by its host, with the switcher open.
        let mut h = Harness::new(&repo, Some(&output), width, height);
        h.connect(&repo, false);
        let mut existing = None;
        h.update(|p, _, _| {
            existing = p
                .preferences
                .value
                .machines
                .list()
                .iter()
                .find(|m| m.name == "workstation")
                .map(|m| m.id.clone());
        });
        let id = existing.unwrap_or_else(|| workstation(&mut h));
        h.update(|p, window, cx| {
            p.settings_open = false;
            let client = p.host_client();
            p.use_machine_client(client, id.clone(), false, window, cx);
            p.host.connection.connecting = false;
            p.host.connection.connected = true;
            p.machines.fresh_link = true;
            let generation = p.host_workspace_generation();
            let view = plait_client::host::workspace::View {
                schema: 1,
                host: plait_client::host::workspace::HostIdentity {
                    id: "scene-host".into(),
                    name: "workstation".into(),
                    platform: "linux".into(),
                },
                revision: 1,
                projects: ["/srv/api", "/srv/web"]
                    .into_iter()
                    .map(|path| plait_client::host::workspace::Project {
                        path: path.into(),
                        hidden: false,
                        ..Default::default()
                    })
                    .collect(),
                worktrees: Vec::new(),
                seen: Vec::new(),
                providers_revision: 0,
                status: Default::default(),
            };
            p.apply_workspace(generation, view, window, cx);
            p.navigation.menu = Some("machines".into());
            cx.notify();
        });
        h.capture(&format!("remote-switcher-{suffix}"));
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn copying_a_machine_error_keeps_the_whole_message() {
    if !isolated("machines::copying_a_machine_error_keeps_the_whole_message") {
        return;
    }
    let repo = std::env::temp_dir();
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    open(&mut h);
    h.update(|p, _, _| p.machines.note = Some((SSH_AUTH_NOTE.into(), true)));
    assert!(
        h.draw_a11y()
            .nodes
            .iter()
            .any(|n| n.value.as_deref() == Some(SSH_AUTH_NOTE))
    );
    super::settings_lists::click_label(&mut h, "Copy machine message");
    h.update(|_, _, cx| {
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some(SSH_AUTH_NOTE)
        )
    });
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn machines_are_labelled_and_validate_input() {
    if !isolated("machines::machines_are_labelled_and_validate_input") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-machines-scenes-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    for (width, height) in [(1380., 860.), (900., 600.)] {
        for (name, install, required) in scenes() {
            let mut h = Harness::new(&repo, None, width, height);
            h.connect(&repo, false);
            open(&mut h);
            install(&mut h);
            let frame = h.draw_a11y();
            frame.assert_no_duplicates(name);
            for required in required {
                assert!(
                    frame
                        .nodes
                        .iter()
                        .any(|n| n.label.as_deref() == Some(*required)),
                    "{name} missing {required} at {width}"
                );
            }
        }
    }
    // Nothing typed, and an option for a name, are refused with a reason.
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    open(&mut h);
    add_sheet(&mut h, "");
    h.update(|p, window, cx| {
        assert!(!p.settings_open, "the sheet takes Settings' place");
        p.check_add_machine(window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert!(
            sheet
                .error
                .as_ref()
                .unwrap()
                .starts_with("Type the machine")
        );
        assert!(!sheet.flow.started());
        let field = sheet.machine.clone();
        field.update(cx, |field, cx| field.set_text("-oProxyCommand=x", cx));
    });
    h.update(|p, window, cx| {
        p.check_add_machine(window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert!(sheet.error.is_some(), "an option is not a destination");
        let field = sheet.machine.clone();
        field.update(cx, |field, cx| field.set_text("you@workstation", cx));
    });
    h.update(|p, window, cx| {
        p.check_add_machine(window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert!(sheet.error.is_none() && sheet.flow.busy());
    });
    // Nothing is saved while the checks run, or when the sheet is edited.
    reached(
        &mut h,
        Ok(plait_client::machine_add::Reached::Ssh(linux_probe(true))),
    );
    connected(&mut h);
    h.update(|p, window, cx| {
        assert_eq!(p.preferences.value.machines.list().len(), 1);
        let sheet = p.machines.add.as_ref().unwrap();
        assert_eq!(sheet.name.read(cx).text(), "build");
        // A name another machine has is refused and the sheet stays.
        let taken = p.preferences.value.machines.list()[0].name.clone();
        let name = sheet.name.clone();
        name.update(cx, |field, cx| field.set_text(&taken, cx));
        p.finish_add_machine(false, window, cx);
        assert!(p.machines.add.as_ref().unwrap().error.is_some());
        assert_eq!(p.preferences.value.machines.list().len(), 1);
        name.update(cx, |field, cx| field.set_text("workstation", cx));
    });
    h.update(|p, window, cx| {
        assert!(
            p.machines.add.as_ref().unwrap().flow.ready().is_some(),
            "renaming keeps the checks"
        );
        p.finish_add_machine(false, window, cx);
        assert!(p.machines.add.is_none());
        let machines = p.preferences.value.machines.list();
        assert_eq!(machines.len(), 2);
        assert_eq!(machines[1].name, "workstation");
        assert_eq!(p.machine_label(), "This Mac", "adding does not switch");
        assert!(p.settings_open, "Settings returns when the sheet closes");
        assert_eq!(p.machines.note, Some(("Added workstation.".into(), false)));
    });

    // Editing the machine forgets the checks made for the old one, and
    // switching starts a connection to the machine just saved.
    add_sheet(&mut h, "you@build");
    reached(
        &mut h,
        Ok(plait_client::machine_add::Reached::Ssh(linux_probe(true))),
    );
    connected(&mut h);
    h.update(|p, _, cx| {
        let field = p.machines.add.as_ref().unwrap().machine.clone();
        field.update(cx, |field, cx| field.set_text("you@laptop", cx));
    });
    h.update(|p, window, cx| {
        let sheet = p.machines.add.as_ref().unwrap();
        assert!(!sheet.flow.started() && sheet.flow.ready().is_none());
        p.finish_add_machine(true, window, cx);
        assert!(
            p.machines.add.is_some(),
            "nothing to save before the checks pass"
        );
        p.check_add_machine(window, cx);
    });
    reached(
        &mut h,
        Ok(plait_client::machine_add::Reached::Ssh(linux_probe(true))),
    );
    connected(&mut h);
    h.update(|p, window, cx| {
        assert_eq!(
            p.machines.add.as_ref().unwrap().name.read(cx).text(),
            "build"
        );
        p.finish_add_machine(true, window, cx);
        assert!(p.machines.add.is_none() && !p.settings_open);
        let machines = p.preferences.value.machines.list();
        assert_eq!(machines.len(), 3);
        assert_eq!(p.machines.connecting.as_ref(), Some(&machines[2].id));
    });
    // A suggestion types itself, keeps a user typed first, and goes once the
    // checks start; a direct Tailscale connection is offered no SSH alias.
    h.update(|p, window, cx| {
        p.cancel_machine_switch();
        p.open_add_machine(window, cx);
    });
    known_machines(&mut h);
    h.update(|p, _, cx| {
        let field = p.machines.add.as_ref().unwrap().machine.clone();
        field.update(cx, |field, cx| field.set_text("you@st", cx));
    });
    let frame = h.draw_a11y();
    let labels = |frame: &super::super::a11y::A11yFrame| -> Vec<String> {
        frame
            .nodes
            .iter()
            .filter_map(|node| node.label.clone())
            .filter(|label| label.contains("Tailscale ·") || label.contains("SSH config"))
            .collect()
    };
    assert_eq!(labels(&frame), ["you@studio, Tailscale · macOS · online"]);
    let chip = frame
        .nodes
        .iter()
        .find(|node| node.label.as_deref() == Some("you@studio, Tailscale · macOS · online"))
        .unwrap()
        .bounds;
    super::settings_modal::click(
        &mut h,
        f32::from(chip.center().x),
        f32::from(chip.center().y),
    );
    h.update(|p, _, cx| {
        let sheet = p.machines.add.as_mut().unwrap();
        assert_eq!(sheet.machine.read(cx).text(), "you@studio");
        let field = sheet.machine.clone();
        field.update(cx, |field, cx| field.set_text("", cx));
        sheet.via = plait_client::machine_add::Via::Tailnet;
        cx.notify();
    });
    assert_eq!(
        labels(&h.draw_a11y()),
        [
            "studio, Tailscale · macOS · online",
            "nas, Tailscale · Linux · offline"
        ]
    );
    h.update(|p, _, cx| {
        let field = p.machines.add.as_ref().unwrap().machine.clone();
        field.update(cx, |field, cx| field.set_text("studio", cx));
    });
    h.update(|p, window, cx| p.check_add_machine(window, cx));
    assert!(labels(&h.draw_a11y()).is_empty());
    h.update(|p, window, cx| p.close_add_machine(window, cx));

    // Renaming keeps the entry. An empty or taken name is refused in the row.
    open(&mut h);
    let (mut first, mut local_name) = (None, String::new());
    h.update(|p, window, cx| {
        let machines = p.preferences.value.machines.list();
        local_name = machines[0].name.clone();
        first = Some(machines[1].id.clone());
        p.start_machine_rename(machines[0].id.clone(), window, cx);
        assert!(p.machines.rename.is_none(), "this Mac keeps its own name");
        p.start_machine_rename(first.clone().unwrap(), window, cx);
        let field = p.machines.rename.as_ref().unwrap().field.clone();
        assert_eq!(field.read(cx).text(), "workstation");
        field.update(cx, |field, cx| field.set_text("  ", cx));
        p.save_machine_rename(window, cx);
        assert!(p.machines.rename.as_ref().unwrap().error.is_some());
        field.update(cx, |field, cx| field.set_text(&local_name, cx));
        p.save_machine_rename(window, cx);
        assert!(p.machines.rename.as_ref().unwrap().error.is_some());
        field.update(cx, |field, cx| field.set_text(" build box ", cx));
        p.save_machine_rename(window, cx);
        assert!(p.machines.rename.is_none());
        let machine = &p.preferences.value.machines.list()[1];
        assert_eq!(
            (&machine.id, machine.name.as_str()),
            (first.as_ref().unwrap(), "build box")
        );
    });
    // Escape leaves a rename without closing Settings.
    h.update(|p, window, cx| p.start_machine_rename(first.clone().unwrap(), window, cx));
    h.draw();
    h.keystroke("escape");
    h.update(|p, _, _| assert!(p.machines.rename.is_none() && p.settings_open));

    // Editing a connection keeps the entry and its name, and saves only
    // after the machine answers at the new address.
    h.update(|p, window, cx| {
        let local = p.preferences.value.machines.list()[0].id.clone();
        p.open_edit_connection(local, window, cx);
        assert!(
            p.machines.add.is_none(),
            "this Mac has no connection to edit"
        );
        p.open_edit_connection(first.clone().unwrap(), window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert_eq!(sheet.machine.read(cx).text(), "you@workstation");
        assert!(!sheet.options_open);
        // Checking the connection as it is saved is allowed.
        p.check_add_machine(window, cx);
        assert!(p.machines.add.as_ref().unwrap().flow.busy());
        // Another saved machine's address is not.
        let field = p.machines.add.as_ref().unwrap().machine.clone();
        field.update(cx, |field, cx| field.set_text("you@laptop", cx));
    });
    h.update(|p, window, cx| {
        p.check_add_machine(window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert_eq!(sheet.error.as_deref(), Some("build is already saved."));
        let (field, port) = (sheet.machine.clone(), sheet.ssh_port.clone());
        field.update(cx, |field, cx| field.set_text("you@elsewhere", cx));
        port.update(cx, |field, cx| field.set_text("2222", cx));
    });
    h.update(|p, window, cx| {
        p.check_add_machine(window, cx);
        p.finish_add_machine(false, window, cx);
        assert!(
            p.machines.add.is_some(),
            "nothing is saved before it answers"
        );
    });
    reached(
        &mut h,
        Ok(plait_client::machine_add::Reached::Ssh(linux_probe(true))),
    );
    connected(&mut h);
    h.update(|p, window, cx| {
        p.finish_add_machine(false, window, cx);
        assert!(p.machines.add.is_none() && p.settings_open);
        let machines = p.preferences.value.machines.list();
        assert_eq!(machines.len(), 3);
        let machine = &machines[1];
        assert_eq!(
            (&machine.id, machine.name.as_str()),
            (first.as_ref().unwrap(), "build box")
        );
        assert_eq!(
            machine.transport,
            Transport::Ssh {
                destination: SshDestination::new("you@elsewhere").unwrap(),
                port: Some(2222),
                store: None,
            }
        );
        assert_eq!(
            p.machines.note,
            Some(("Saved the connection to build box.".into(), false))
        );
        // Its options open by themselves now that it has one.
        p.open_edit_connection(first.clone().unwrap(), window, cx);
        let sheet = p.machines.add.as_ref().unwrap();
        assert!(sheet.options_open);
        assert_eq!(sheet.ssh_port.read(cx).text(), "2222");
        p.close_add_machine(window, cx);
    });

    // Escape closes the sheet and saves nothing.
    h.update(|p, window, cx| {
        p.cancel_machine_switch();
        p.open_add_machine(window, cx);
    });
    h.draw();
    h.keystroke("escape");
    h.update(|p, _, _| {
        assert!(p.machines.add.is_none());
        assert_eq!(p.preferences.value.machines.list().len(), 3);
    });
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn remote_path_validation() {
    assert!(super::super::valid_remote_path("/srv/project"));
    assert!(!super::super::valid_remote_path(""));
    assert!(!super::super::valid_remote_path("relative/path"));
    assert!(!super::super::valid_remote_path("/srv/\nproject"));
}

#[core::prelude::v1::test]
fn remote_handoffs_are_blocked() {
    if !isolated("machines::remote_handoffs_are_blocked") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-remote-handoffs-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.update(|p, _, cx| {
        p.host_local = false;
        p.open_in_editor(cx);
        p.show_in_finder(cx);
        p.open_terminal(cx);
        assert!(p.ways_out.started.is_empty());
        assert_eq!(p.notice.as_deref(), Some(super::super::REMOTE_UNAVAILABLE));
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn remote_project_path_opens_only_absolute_paths() {
    if !isolated("machines::remote_project_path_opens_only_absolute_paths") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-remote-path-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.update(|p, window, cx| {
        p.host_local = false;
        // As after a real switch: the link is new, so opening a project does not relink.
        p.machines.fresh_link = true;
        p.run_command(
            &p.machines.active.clone(),
            super::super::commands::Command::OpenRemoteProject("relative".into()),
            None,
            window,
            cx,
        );
        assert!(!p.lists().opened.contains(&PathBuf::from("relative")));
        p.run_command(
            &p.machines.active.clone(),
            super::super::commands::Command::OpenRemoteProject("/remote/project".into()),
            None,
            window,
            cx,
        );
        assert!(p.lists().opened.contains(&PathBuf::from("/remote/project")));
        // Another machine's path is never saved as one of this Mac's projects.
        assert!(
            !p.preferences
                .value
                .navigation
                .opened
                .contains(&PathBuf::from("/remote/project"))
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn remote_machine_reads_git_through_its_host() {
    if !isolated("machines::remote_machine_reads_git_through_its_host") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-remote-jobs-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.settle();
    h.update(|p, _, cx| {
        assert!(matches!(p.state.repository.snapshot(), Load::Ready(_)));
        // Point the remote machine at an unavailable host socket, so a read
        // sent to it fails; this Mac's host must not answer for it.
        p.host_local = false;
        p.host_client = plait_client::host::Client::local_or_unavailable();
        p.state.repository.refresh();
        p.pump(cx);
    });
    h.settle();
    h.update(|p, _, _| {
        assert!(
            matches!(p.state.repository.snapshot(), Load::Error(_)),
            "this Mac's Git answered for a remote checkout"
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// A remote machine's window lists only what its host names, under the
/// host's own name, and never what this Mac had open.
#[core::prelude::v1::test]
fn a_remote_window_shows_only_its_hosts_workspace() {
    if !isolated("machines::a_remote_window_shows_only_its_hosts_workspace") {
        return;
    }
    use plait_client::host::workspace::{HostIdentity, Project, View};
    let scratch = std::env::temp_dir().join(format!("plait-remote-ws-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.update(|p, window, cx| {
        let mac = p.lists().opened.clone();
        // Switching machines starts empty: none of this Mac's threads remain.
        let remote = plait_client::machines::MachineId::new("workstation").unwrap();
        let client = p.host_client();
        p.use_machine_client(client, remote, false, window, cx);
        assert!(p.host.connection.threads().is_empty());
        // The host's view arrives once the link is up, as it would be here.
        p.host.connection.connecting = false;
        p.host.connection.connected = true;
        p.machines.fresh_link = true;
        let generation = p.host_workspace_generation();
        let view = View {
            schema: 1,
            host: HostIdentity {
                id: "host-1".into(),
                name: "arthur".into(),
                platform: "linux".into(),
            },
            revision: 3,
            projects: vec![Project {
                path: "/srv/api".into(),
                hidden: false,
                ..Default::default()
            }],
            worktrees: Vec::new(),
            seen: Vec::new(),
            providers_revision: 0,
            status: Default::default(),
        };
        assert!(p.apply_workspace(generation, view, window, cx));
        let names = p
            .state
            .projects
            .iter()
            .map(|project| project.checkout.clone())
            .collect::<Vec<_>>();
        assert_eq!(names, vec![PathBuf::from("/srv/api")]);
        assert_eq!(p.machine_label(), "arthur");
        assert!(!p.state.projects[0].machines[0].local);
        // This Mac's saved lists are untouched.
        assert_eq!(p.preferences.value.navigation.opened, mac);

        // Back on this Mac, the other machine's folder is not one of its projects.
        let client = p.host_client();
        p.use_machine_client(client, Default::default(), true, window, cx);
        assert!(
            !p.state
                .projects
                .iter()
                .any(|project| project.checkout == std::path::Path::new("/srv/api"))
        );
        // A late view from the machine just left is refused.
        let late = View {
            schema: 1,
            host: HostIdentity {
                id: "host-1".into(),
                name: "arthur".into(),
                platform: "linux".into(),
            },
            revision: 4,
            projects: Vec::new(),
            worktrees: Vec::new(),
            seen: Vec::new(),
            providers_revision: 0,
            status: Default::default(),
        };
        assert!(!p.apply_workspace(generation, late, window, cx));
        let generation = p.host_workspace_generation();
        let view = View {
            schema: 1,
            host: HostIdentity {
                id: "local-host".into(),
                name: "mac".into(),
                platform: "macos".into(),
            },
            revision: 3,
            projects: vec![Project {
                path: repo.clone(),
                hidden: false,
                ..Default::default()
            }],
            worktrees: Vec::new(),
            seen: Vec::new(),
            providers_revision: 0,
            status: Default::default(),
        };
        assert!(p.apply_workspace(generation, view, window, cx));
        assert_eq!(p.host.creation.checkout, repo);
        assert!(
            !p.state
                .projects
                .iter()
                .any(|project| project.checkout == std::path::Path::new("/srv/api"))
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// A change the host saw in the open checkout makes it read again; nothing polls.
#[core::prelude::v1::test]
fn a_watched_change_rereads_the_open_checkout() {
    if !isolated("machines::a_watched_change_rereads_the_open_checkout") {
        return;
    }
    use plait_client::host::workspace::{HostIdentity, Project, View};
    let scratch = std::env::temp_dir().join(format!("plait-watched-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.settle();
    h.update(|p, window, cx| {
        let open = p.state.repository.path().to_owned();
        let view = |count: u64| View {
            schema: 1,
            host: HostIdentity {
                id: "this-mac".into(),
                name: "mac".into(),
                platform: "macos".into(),
            },
            revision: 1,
            projects: vec![Project {
                path: open.clone(),
                hidden: false,
                ..Default::default()
            }],
            worktrees: Vec::new(),
            seen: Vec::new(),
            providers_revision: 0,
            status: [(open.clone(), count)].into_iter().collect(),
        };
        let generation = p.host_workspace_generation();
        assert!(p.apply_workspace(generation, view(0), window, cx));
        // Drain the reread the first view asks for.
        while p.state.next_repository_job().is_some() {}
        p.state.repository.data.snapshot = plait_client::state::Load::Empty;
        assert!(p.apply_workspace(generation, view(0), window, cx));
        assert!(
            p.state.next_repository_job().is_none(),
            "an unchanged counter reread"
        );
        assert!(p.apply_workspace(generation, view(1), window, cx));
        assert!(
            matches!(
                p.state.repository.snapshot(),
                plait_client::state::Load::Loading
            ),
            "a moved counter did not reread the open checkout"
        );
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Each machine keeps its own tabs: switching puts this one's away and starts
/// empty, and restoring waits for the new host's copy for this device.
#[core::prelude::v1::test]
fn switching_machines_puts_the_previous_tabs_away() {
    if !isolated("machines::switching_machines_puts_the_previous_tabs_away") {
        return;
    }
    use plait_client::host::workspace::{HostIdentity, View};
    let scratch = std::env::temp_dir().join(format!("plait-machine-tabs-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repo, None, 900., 600., None);
    h.connect(&repo, false);
    h.update(|p, window, cx| {
        assert!(!p.tabs.model.tabs().is_empty(), "the fixture opens a tab");
        let remote = plait_client::machines::MachineId::new("workstation").unwrap();
        let local_read = p.tab_read();
        let before_round_trip = p.tab_read();
        let client = p.host_client();
        p.use_machine_client(client, remote, false, window, cx);
        assert!(
            p.tabs.model.tabs().is_empty(),
            "this Mac's tabs followed the window"
        );
        p.tabs.persistence.bytes = Some(vec![7]);
        assert!(!p.apply_local_tab_read(local_read, Some(repo.clone()), Ok(Some(vec![1]))));
        assert_eq!(p.tabs.persistence.bytes, Some(vec![7]));
        assert!(p.tabs.persistence.path.is_none());
        assert!(!p.tabs.persistence.restored);
        // The new host names itself: its tabs for this device are read before any restore.
        p.host.connection.connecting = false;
        p.host.connection.connected = true;
        p.machines.fresh_link = true;
        let generation = p.host_workspace_generation();
        let view = View {
            schema: 1,
            host: HostIdentity {
                id: "host-2".into(),
                name: "arthur".into(),
                platform: "linux".into(),
            },
            revision: 0,
            projects: Vec::new(),
            worktrees: Vec::new(),
            seen: Vec::new(),
            providers_revision: 0,
            status: Default::default(),
        };
        assert!(p.apply_workspace(generation, view, window, cx));
        assert!(
            p.tabs.persistence.host_loading,
            "the host's tabs were not asked for"
        );
        p.try_restore_tabs(window, cx);
        assert!(
            !p.tabs.persistence.restored,
            "restored before the host's tabs arrived"
        );
        let client = p.host_client();
        p.use_machine_client(client, Default::default(), true, window, cx);
        assert!(!p.apply_local_tab_read(before_round_trip, Some(repo.clone()), Ok(Some(vec![1]))));
        assert!(!p.tabs.persistence.loaded);
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Folding a project on one machine leaves the same path open on another (#132).
#[core::prelude::v1::test]
fn folded_projects_stay_with_their_machine() {
    if !isolated("machines::folded_projects_stay_with_their_machine") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-same-fold-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.update(|p, _, _| {
        let local = p.machines.active.clone();
        p.set_project_collapsed(repo.clone(), true);
        assert!(p.project_collapsed(&repo));
        p.machines.active = plait_client::machines::MachineId::new("workstation").unwrap();
        assert!(!p.project_collapsed(&repo));
        p.machines.active = local;
        assert!(p.project_collapsed(&repo));
        p.set_project_collapsed(repo.clone(), false);
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

/// Switching machines saves the outgoing workspace while its locality still
/// applies, and the next host is not asked about the folder carried over from
/// the previous machine (#132).
#[core::prelude::v1::test]
fn a_switch_saves_and_probes_only_what_belongs_to_each_machine() {
    if !isolated("machines::a_switch_saves_and_probes_only_what_belongs_to_each_machine") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-switch-save-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    h.update(|p, window, cx| {
        let local = p.machines.active.clone();
        let remote = plait_client::machines::MachineId::new("workstation").unwrap();
        p.session.data = Some(plait_client::session::Session::empty("/host".into()));
        assert_eq!(p.probed_checkout(), Some(repo.clone()));
        // On the remote machine, with one of its folders open.
        let client = p.host_client();
        p.use_machine_client(client, remote, false, window, cx);
        // The folder still open is this computer's, carried over: not probed.
        assert_eq!(p.probed_checkout(), None);
        p.host_workspace.checkout_carried = false;
        p.host.creation.checkout = "/srv/remote-project".into();
        // Switching home saves the remote folder as the remote's, not as this
        // computer's restored folder.
        p.session.data.as_mut().unwrap().checkout = None;
        let client = p.host_client();
        p.use_machine_client(client, local, true, window, cx);
        assert_eq!(p.session.data.as_ref().unwrap().checkout, None);
        p.session.data = None;
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn build_cache_line_is_capability_gated_and_confirms_clear() {
    if !isolated("machines::build_cache_line_is_capability_gated_and_confirms_clear") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-cache-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let mut h = Harness::new(&repo, None, 900., 600.);
    h.connect(&repo, false);
    open(&mut h);

    // Older hosts without build_cache_v1 hide the build caches line.
    let older = h.draw_a11y();
    older.assert_no_duplicates("machines-older-host");
    assert!(!older.nodes.iter().any(|n| {
        n.label
            .as_deref()
            .is_some_and(|l| l.starts_with("Build caches:"))
    }));

    // While the host is measuring caches in the background, show the measuring label.
    h.update(|p, _, cx| {
        p.host.connection.has_build_cache = true;
        let epoch = p.host.connection.epoch;
        p.machines.build_cache.sync(epoch);
        p.machines.build_cache.complete_status(
            epoch,
            Ok(plait_client::host::build_cache::Status {
                schema: 1,
                total_bytes: 0,
                idle_bytes: 0,
                thread_count: 2,
                active_count: 0,
                cap_bytes: 20_000_000_000,
                measuring: true,
            }),
        );
        cx.notify();
    });
    // Build caches are under Advanced, which starts closed.
    let closed = h.draw_a11y();
    closed.assert_no_duplicates("machines-build-cache-closed");
    assert!(closed.has_node(Role::Button, |n| n.label.as_deref() == Some("Advanced")));
    assert!(!closed.nodes.iter().any(|n| {
        n.value
            .as_deref()
            .is_some_and(|v| v.starts_with("Build caches:"))
    }));
    h.update(|p, _, cx| {
        p.settings_advanced.insert(SettingsTab::Machines);
        cx.notify();
    });
    let measuring = h.draw_a11y();
    measuring.assert_no_duplicates("machines-build-cache-measuring");
    assert!(
        measuring
            .nodes
            .iter()
            .any(|n| n.value.as_deref() == Some("Build caches: measuring…"))
    );
    assert!(
        !measuring
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some("Clear build caches"))
    );

    // Capable host shows the total and Clear control, then confirms before clearing.
    h.update(|p, _, cx| {
        let epoch = p.host.connection.epoch;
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
    let ready = h.draw_a11y();
    ready.assert_no_duplicates("machines-build-cache-ready");
    assert!(
        ready
            .nodes
            .iter()
            .any(|n| n.value.as_deref() == Some("Build caches: 4.2 GB"))
    );
    assert!(
        ready
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some("Clear build caches"))
    );

    h.update(|p, _, cx| {
        p.machines.build_cache.confirm_clear = true;
        cx.notify();
    });
    let confirm = h.draw_a11y();
    confirm.assert_no_duplicates("machines-build-cache-confirm");
    assert!(
        confirm
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some("Clear idle caches"))
    );
    assert!(
        confirm
            .nodes
            .iter()
            .any(|n| n.label.as_deref() == Some("Cancel"))
    );

    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

fn checking(p: &mut Plait, id: &plait_client::machines::MachineId) -> u64 {
    p.machines.check_serial += 1;
    p.machines.install = Some(super::super::machine_install::MachineInstall {
        id: id.clone(),
        name: "workstation".into(),
        stage: super::super::machine_install::Stage::Checking,
    });
    p.machines.check_serial
}

#[core::prelude::v1::test]
fn removing_a_machine_removes_every_message_about_it() {
    if !isolated("machines::removing_a_machine_removes_every_message_about_it") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-machine-notes-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::new(&repository, None, 900., 600.);
    h.connect(&repository, false);
    let id = workstation(&mut h);
    h.update(|p, window, cx| {
        p.note_unreachable(&id, "Could not reach workstation. No answer.".into(), cx);
        p.machines.failed_switch = Some(id.clone());
        p.machines.failed_reason = Some("No answer.".into());
        checking(p, &id);
        p.remove_machine(id.clone(), window, cx);
        assert!(p.preferences.value.machines.get(&id).is_none());
        assert!(p.machines.note.is_none() && p.machines.note_for.is_none());
        assert!(p.machines.install.is_none());
        assert!(p.machines.failed_switch.is_none() && p.machines.failed_reason.is_none());
    });
}

#[core::prelude::v1::test]
fn a_machine_check_ends_its_progress_line_on_success_failure_or_time() {
    if !isolated("machines::a_machine_check_ends_its_progress_line_on_success_failure_or_time") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-machine-check-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::new(&repository, None, 900., 600.);
    let id = workstation(&mut h);
    h.update(|p, _, _| {
        let failed: Result<plait_client::remote::install::Probe, String> =
            Err("SSH connection failed".into());
        let serial = checking(p, &id);
        p.machines.finish_check(&id, serial, failed.clone());
        assert!(p.machines.install.is_none(), "a failed check ends");
        // A result from an older check leaves the newer one running.
        let old = checking(p, &id);
        let newer = checking(p, &id);
        p.machines.finish_check(&id, old, failed);
        assert!(p.machines.install.is_some());
        // A check that never answers ends when its time is up, and only then.
        assert!(!p.machines.end_check(old));
        assert!(p.machines.end_check(newer));
        assert!(p.machines.install.is_none());
    });
}

#[core::prelude::v1::test]
fn a_failure_clears_after_its_time_unless_the_machine_is_still_failing() {
    if !isolated("machines::a_failure_clears_after_its_time_unless_the_machine_is_still_failing") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-machine-expiry-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::new(&repository, None, 900., 600.);
    let id = workstation(&mut h);
    h.update(|p, window, cx| {
        p.note_unreachable(&id, "Could not reach workstation. No answer.".into(), cx);
        let first = p.machines.note_serial;
        p.machines.failed_switch = Some(id.clone());
        assert!(!p.machines.expire_note(first), "a current failure stays");
        p.machines.failed_switch = None;
        assert!(p.machines.expire_note(first));
        assert!(p.machines.note.is_none());
        // A retry with the same words is not cleared by the first timer.
        p.note_unreachable(&id, "Could not reach workstation. No answer.".into(), cx);
        assert!(!p.machines.expire_note(first));
        assert!(p.machines.note.is_some());
        // A new attempt clears the failure.
        p.use_machine(id.clone(), window, cx);
        assert!(p.machines.note.is_none());
        // The startup-restore notice goes with its machine.
        p.machine_restore_notice = Some("Could not reach workstation.".into());
        p.machines.restore_for = Some(id.clone());
        p.remove_machine(id.clone(), window, cx);
        assert!(p.machine_restore_notice.is_none());
    });
}
