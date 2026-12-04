//! Every saved machine in one sidebar, from scripted links: no scene opens a
//! connection. The machines are named neutrally, and the folders are made up.
use super::*;
use crate::ui::host_workspace::Source;
use plait_client::{
    host::workspace::{self, HostIdentity},
    machine_links::{Answer, Counts, Reading, Rows},
    machines::Transport,
    remote::ssh::SshDestination,
};
use std::sync::atomic::{AtomicBool, Ordering};

fn project(path: &Path, root: &str) -> workspace::Project {
    workspace::Project {
        path: path.into(),
        vcs: Some("git".into()),
        fingerprint: Some(plait_protocol::host::git::Fingerprint {
            roots: vec![root.into()],
            remote: None,
        }),
        ..Default::default()
    }
}

fn identity(id: &str) -> HostIdentity {
    HostIdentity {
        id: id.into(),
        name: id.into(),
        platform: "linux".into(),
    }
}

fn thread(id: &str, checkout: &Path, title: &str, status: ThreadStatus, age: u64) -> ThreadSummary {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    ThreadSummary {
        id: id.into(),
        checkout: checkout.into(),
        title: Some(title.into()),
        status,
        created_at: Some(now - age - 60_000),
        updated_at: Some(now - age),
        ..Default::default()
    }
}

fn answer(working: usize, need_you: usize, rows: Rows) -> Answer {
    Answer {
        reading: Reading {
            counts: Counts {
                working,
                need_you,
                automations: Some(0),
            },
            host_version: Some("0.1.0".into()),
        },
        rows,
    }
}

/// What `studio` lists: a copy of the window's project with two threads,
/// one waiting on the person, and a project the window's machine lacks.
fn studio_rows() -> Rows {
    let (app, site) = (Path::new("/srv/app"), Path::new("/srv/site"));
    Rows {
        host: Some(identity("h-studio")),
        projects: vec![project(app, "root-app"), project(site, "root-site")],
        threads: vec![
            thread(
                "s-review",
                app,
                "Review the migration",
                ThreadStatus::AwaitingApproval,
                240_000,
            ),
            thread(
                "s-older",
                app,
                "Tidy the fixtures",
                ThreadStatus::Idle,
                7_200_000,
            ),
            thread(
                "s-site",
                site,
                "Draft the changelog page",
                ThreadStatus::Running,
                30_000,
            ),
        ],
        ..Default::default()
    }
}

/// What `build` lists: another copy of the window's project.
fn build_rows() -> Rows {
    let app = Path::new("/work/app");
    Rows {
        host: Some(identity("h-build")),
        projects: vec![project(app, "root-app")],
        threads: vec![thread(
            "b-suite",
            app,
            "Run the long suite",
            ThreadStatus::Running,
            90_000,
        )],
        ..Default::default()
    }
}

/// A window on `laptop` with two threads of its own, and two more saved
/// machines whose links have answered: `studio` and `build`. Setting
/// `build_off` makes `build` stop answering at its next read.
fn three_machines(
    repo: &Path,
    output: Option<&Path>,
    width: f32,
    height: f32,
    build_off: Arc<AtomicBool>,
) -> Harness {
    let mut h = Harness::with_host(repo, output, width, height, None);
    h.connect(repo, false);
    let own = repo.to_owned();
    h.update(|p, _, cx| {
        p.sidebar = true;
        p.host.connection.status.as_mut().unwrap().protocol_version = 3;
        p.navigation.collapsed.clear();
        p.preferences.value.navigation = Default::default();
        p.preferences.value.listed_machine = None;
        *p.host.connection.threads_mut() = vec![
            thread(
                "mine-build",
                &own,
                "Build the desktop",
                ThreadStatus::Running,
                60_000,
            ),
            thread(
                "mine-plan",
                &own,
                "Plan the release",
                ThreadStatus::Idle,
                3_600_000,
            ),
        ];
        // The window's host names itself and its project's root commit.
        p.host_workspace.source = Source::Host(identity("h-laptop"));
        p.host_workspace.projects = vec![project(&own, "root-app")];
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
                    host: "build".into(),
                    port: 7744,
                },
            )
            .unwrap();
        machines
            .set_tint(&studio, Some(plait_client::machine_tint::Tint::Teal))
            .unwrap();
        p.machines.links_allowed = true;
        p.machines.test_link = Some(Arc::new(move |transport| match transport {
            Transport::Ssh { .. } => Ok(answer(1, 1, studio_rows())),
            Transport::Tailnet { host, .. } if host != "build" => Err("No answer.".into()),
            Transport::Tailnet { .. } if build_off.load(Ordering::SeqCst) => {
                Err("No answer.".into())
            }
            Transport::Tailnet { .. } => Ok(answer(1, 0, build_rows())),
            Transport::Local => Err("Not started.".into()),
        }));
        p.rebuild_projects(cx);
        // With no link answered yet, the sidebar is the window's own.
        assert!(p.elsewhere().is_empty());
        p.sync_machine_links(cx);
    });
    h.cx.run_until_parked();
    h.update(|p, _, _| {
        // Keep the captures independent of the workstation.
        p.state.projects[0].machines[0].name = "laptop".into();
        let found = p.elsewhere();
        assert_eq!(found.machines.len(), 2);
        assert_eq!(found.only.len(), 1);
    });
    h
}

/// Presses the control with this accessible name.
#[cfg(debug_assertions)]
fn press(h: &mut Harness, label: &str) {
    let frame = h.draw_a11y();
    let node = frame
        .nodes
        .iter()
        .find(|node| node.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("a control named {label}"));
    let center = node.bounds.center();
    super::settings_modal::click(h, center.x.into(), center.y.into());
}

/// The accessible names of the rows the sidebar draws now, top to bottom.
#[cfg(debug_assertions)]
fn drawn_rows(h: &mut Harness) -> Vec<String> {
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("sidebar-every-machine");
    let mut rows: Vec<_> = frame
        .nodes
        .iter()
        .filter(|node| node.role == Role::TreeItem)
        .filter_map(|node| Some((node.bounds.top(), node.label.clone()?)))
        .collect();
    rows.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    rows.into_iter().map(|(_, label)| label).collect()
}

/// The accessible names of all the sidebar's rows, top to bottom. The list
/// draws only what fits, so a short window is read twice: from the top, and
/// scrolled to its end. It is left at the top.
#[cfg(debug_assertions)]
fn tree_labels(h: &mut Harness) -> Vec<String> {
    let mut labels = drawn_rows(h);
    h.update(|p, _, _| {
        let scroll = &p.navigation.scroll;
        if let Some(last) = scroll.item_count().checked_sub(1) {
            scroll.scroll_to_reveal_item(last);
        }
    });
    for label in drawn_rows(h) {
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    h.update(|p, _, _| p.navigation.scroll.scroll_to(ListOffset::default()));
    labels
}

/// The sidebar lists every saved machine's projects and threads; a thread on
/// another machine is opened from its card in one press; and with one saved
/// machine nothing of this is drawn.
#[core::prelude::v1::test]
fn every_machine_is_listed_in_one_sidebar() {
    if !isolated("elsewhere::every_machine_is_listed_in_one_sidebar") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-elsewhere-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let build_off = Arc::new(AtomicBool::new(false));
        let mut h = three_machines(&repo, output.as_deref(), width, height, build_off.clone());
        capture_both(&mut h, &format!("sidebar-every-machine-{suffix}"));
        #[cfg(debug_assertions)]
        {
            let labels = tree_labels(&mut h);
            let position = |starts: &str| {
                labels
                    .iter()
                    .position(|label| label.starts_with(starts))
                    .unwrap_or_else(|| panic!("a row for {starts} in {labels:#?}"))
            };
            // The shared project names the other machines after its own name.
            assert!(
                labels[0].ends_with(", also on studio, build"),
                "{}",
                labels[0]
            );
            // Cards of every machine, in the one order cards take: what
            // waits on the person, then what is working, then the rest.
            let order = [
                "Thread s-review on studio · ",
                "Thread mine-build · ",
                "Thread b-suite on build · ",
                "Thread mine-plan · ",
                "Thread s-older on studio · ",
            ]
            .map(position);
            assert!(order.is_sorted(), "{labels:#?}");
            // The project only on another machine follows, under its machine.
            let site = position("site project, on studio");
            assert!(site > order[4]);
            assert_eq!(position("Thread s-site on studio · "), site + 1);
        }

        // A machine that stops answering keeps its card, drawn as such.
        build_off.store(true, Ordering::SeqCst);
        h.cx.advance_clock(plait_client::machine_links::REFRESH + Duration::from_secs(1));
        h.cx.run_until_parked();
        h.update(|p, _, _| {
            let found = p.elsewhere();
            let build = found.machines.iter().find(|m| m.name == "build").unwrap();
            assert!(!build.online);
        });
        capture_both(&mut h, &format!("sidebar-machine-not-answering-{suffix}"));
        #[cfg(debug_assertions)]
        {
            let labels = tree_labels(&mut h);
            assert!(
                labels
                    .iter()
                    .any(|label| label.starts_with("Thread b-suite on build · Not reachable. ")),
                "{labels:#?}"
            );
        }

        // Folding the other machine's project hides its card and counts it.
        #[cfg(debug_assertions)]
        {
            // In a short window the heading is below what is drawn.
            let reveal_end = |h: &mut Harness| {
                h.update(|p, _, _| {
                    let scroll = &p.navigation.scroll;
                    scroll.scroll_to_reveal_item(scroll.item_count() - 1);
                })
            };
            reveal_end(&mut h);
            press(&mut h, "site project, on studio");
            let labels = tree_labels(&mut h);
            assert!(!labels.iter().any(|l| l.starts_with("Thread s-site")));
            reveal_end(&mut h);
            press(&mut h, "site project, on studio");
            assert!(
                tree_labels(&mut h)
                    .iter()
                    .any(|l| l.starts_with("Thread s-site"))
            );
        }

        // A card's menu offers the one thing that can be done from here.
        let mut studio = None;
        h.update(|p, window, cx| {
            let id = p.preferences.value.machines.list()[1].id.clone();
            p.open_row_menu(format!("elsewhere:{}:s-review", id.as_str()), window, cx);
            studio = Some(id);
        });
        let studio = studio.unwrap();
        capture_both(&mut h, &format!("sidebar-machine-card-menu-{suffix}"));
        #[cfg(debug_assertions)]
        {
            let frame = h.draw_a11y();
            assert!(
                frame
                    .nodes
                    .iter()
                    .any(|node| node.label.as_deref() == Some("Open on studio"))
            );
        }
        h.update(|p, window, cx| p.dismiss_row_menu(window, cx));

        // One press on the card starts the switch and keeps the wish. The
        // window stays where it is until the machine answers.
        #[cfg(debug_assertions)]
        {
            let frame = h.draw_a11y();
            let card = frame
                .nodes
                .iter()
                .find(|node| {
                    node.label
                        .as_deref()
                        .is_some_and(|label| label.starts_with("Thread s-review on studio"))
                })
                .unwrap();
            let center = card.bounds.center();
            super::settings_modal::click(&mut h, center.x.into(), center.y.into());
        }
        #[cfg(not(debug_assertions))]
        h.update(|p, window, cx| p.open_on_machine(studio.clone(), "s-review".into(), window, cx));
        h.update(|p, window, cx| {
            assert_eq!(p.machines.connecting.as_ref(), Some(&studio));
            assert_eq!(
                p.machines.open_after_switch,
                Some((studio.clone(), "s-review".to_owned()))
            );
            assert_ne!(p.machines.active, studio);
            // Nothing opens while the window is still on its own machine.
            p.open_pending_machine_thread(window, cx);
            assert!(p.machines.open_after_switch.is_some());
            assert_ne!(p.host.thread.selected.as_deref(), Some("s-review"));
        });
        capture_both(&mut h, &format!("sidebar-machine-opening-{suffix}"));

        // The machine answered: the window is on it, and once it lists the
        // thread, the thread opens.
        h.update(|p, window, cx| {
            p.use_machine_client(p.host_client(), studio.clone(), false, window, cx);
            p.open_pending_machine_thread(window, cx);
            assert!(p.machines.open_after_switch.is_some(), "not listed yet");
            p.host.connection.set_threads(studio_rows().threads);
            p.open_pending_machine_thread(window, cx);
            assert_eq!(p.machines.open_after_switch, None);
            assert_eq!(p.host.thread.selected.as_deref(), Some("s-review"));
        });

        // With one saved machine, nothing of another is drawn.
        h.update(|p, _, cx| {
            p.preferences.value.machines = Default::default();
            p.machines.active = p.preferences.value.machines.list()[0].id.clone();
            p.sync_machine_links(cx);
            assert!(p.machines.links.is_empty());
            assert!(p.elsewhere().is_empty());
            assert!(p.elsewhere().threads.is_empty());
        });
        #[cfg(debug_assertions)]
        assert!(
            !tree_labels(&mut h)
                .iter()
                .any(|label| label.contains(" on build") || label.contains("also on"))
        );
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// The filter above the projects lists every machine or one, without moving
/// the window: segments for up to three machines and a menu beyond that.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn the_filter_lists_one_machine_or_all() {
    if !isolated("elsewhere::the_filter_lists_one_machine_or_all") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-elsewhere-filter-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = three_machines(&repo, output.as_deref(), width, height, Arc::default());
        let threads = |h: &mut Harness| -> Vec<String> {
            tree_labels(h)
                .into_iter()
                .filter_map(|label| {
                    let rest = label.strip_prefix("Thread ")?;
                    Some(rest.split(" · ").next()?.to_owned())
                })
                .collect()
        };
        let (mut window, mut studio) = (None, None);
        h.update(|p, _, _| {
            window = Some(p.machines.active.clone());
            studio = Some(p.preferences.value.machines.list()[1].id.clone());
        });
        let (window, studio) = (window.unwrap(), studio.unwrap());

        // Every machine is listed until one is chosen.
        assert_eq!(threads(&mut h).len(), 6);
        capture_both(&mut h, &format!("sidebar-filter-all-{suffix}"));

        // One other machine: its copies and threads alone. The window stays.
        press(&mut h, "List studio only");
        h.update(|p, _, _| {
            assert_eq!(p.preferences.value.listed_machine.as_ref(), Some(&studio));
            assert_eq!(p.machines.active, window);
            assert_eq!(p.machines.connecting, None);
        });
        assert_eq!(
            threads(&mut h),
            [
                "s-review on studio",
                "s-older on studio",
                "s-site on studio"
            ]
        );
        let labels = tree_labels(&mut h);
        assert!(labels.iter().any(|l| l == "site project, on studio"));
        assert!(!labels.iter().any(|l| l.contains("Automations")));
        capture_both(&mut h, &format!("sidebar-filter-machine-{suffix}"));

        // A machine with a copy of one project lists that project alone.
        press(&mut h, "List build only");
        assert_eq!(threads(&mut h), ["b-suite on build"]);
        assert!(!tree_labels(&mut h).iter().any(|l| l.starts_with("site ")));

        // The window's own machine: nothing of another.
        press(&mut h, "List This Mac only");
        assert_eq!(threads(&mut h), ["mine-build", "mine-plan"]);
        assert!(!tree_labels(&mut h).iter().any(|l| l.starts_with("site ")));

        press(&mut h, "List every machine");
        h.update(|p, _, _| assert_eq!(p.preferences.value.listed_machine, None));
        assert_eq!(threads(&mut h).len(), 6);

        // Beyond three machines the filter is a button with a menu.
        h.update(|p, _, cx| {
            let mut value = p.preferences.value.clone();
            for name in ["render", "archive"] {
                value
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
            p.set_preferences(value, crate::ui::jump::PreferenceGroup::Machines, cx);
        });
        h.cx.run_until_parked();
        press(&mut h, "Machines listed: All machines");
        capture_both(&mut h, &format!("sidebar-filter-menu-{suffix}"));
        press(&mut h, "List build only");
        h.update(|p, _, _| {
            assert_eq!(p.navigation.menu, None);
            assert_eq!(p.listed_machine().map(|m| m.name.as_str()), Some("build"));
        });
        assert_eq!(threads(&mut h), ["b-suite on build"]);
        let frame = h.draw_a11y();
        assert!(
            frame
                .nodes
                .iter()
                .any(|node| node.label.as_deref() == Some("Machines listed: build"))
        );

        // A machine that lists nothing yet says so.
        press(&mut h, "Machines listed: build");
        press(&mut h, "List render only");
        assert!(threads(&mut h).is_empty());
        let frame = h.draw_a11y();
        assert!(
            frame
                .nodes
                .iter()
                .any(|node| node.value.as_deref() == Some("Nothing is listed on render yet."))
        );

        // Removing the chosen machine lists every machine again.
        h.update(|p, _, cx| {
            let render = p.listed_machine().unwrap().id.clone();
            let mut value = p.preferences.value.clone();
            value.machines.remove(&render).unwrap();
            p.set_preferences(value, crate::ui::jump::PreferenceGroup::Machines, cx);
            assert!(p.listed_machine().is_none());
        });
        assert_eq!(threads(&mut h).len(), 6);
        h.update(|p, _, cx| {
            p.preferences.value.machines = Default::default();
            p.preferences.value.listed_machine = None;
            p.sync_machine_links(cx);
        });
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// `Needs you` counts what waits on every listed machine, and the overview
/// lists what waits on the others, each opening on its machine in one press.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn needs_you_counts_and_lists_every_machine() {
    if !isolated("elsewhere::needs_you_counts_and_lists_every_machine") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-elsewhere-needs-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = three_machines(&repo, output.as_deref(), width, height, Arc::default());
        let has = |h: &mut Harness, name: &str| {
            let frame = h.draw_a11y();
            frame.nodes.iter().any(|node| {
                node.label.as_deref() == Some(name) || node.value.as_deref() == Some(name)
            })
        };
        let mut studio = None;
        h.update(|p, _, _| {
            // Nothing of the window's own waits; one thread on `studio` does.
            assert_eq!(p.needs_me(), 0);
            assert_eq!(p.needs_you(), 1);
            studio = Some(p.preferences.value.machines.list()[1].id.clone());
        });
        let studio = studio.unwrap();
        assert!(has(&mut h, "Needs you, 1"));

        // The count follows the filter: only listed machines count.
        for (choice, count) in [
            ("List This Mac only", 0),
            ("List build only", 0),
            ("List studio only", 1),
            ("List every machine", 1),
        ] {
            press(&mut h, choice);
            assert!(has(&mut h, &format!("Needs you, {count}")), "{choice}");
        }

        // The overview lists what waits elsewhere above this machine's cards.
        press(&mut h, "Needs you, 1");
        capture_both(&mut h, &format!("overview-other-machines-{suffix}"));
        assert!(has(&mut h, "On other machines"));
        assert!(has(&mut h, "1 needs you"));
        h.draw_a11y()
            .assert_no_duplicates("overview-other-machines");
        press(&mut h, "Review the migration. Needs approval on studio");
        h.update(|p, _, _| {
            assert!(p.overview.is_none());
            assert_eq!(p.machines.connecting.as_ref(), Some(&studio));
            assert_eq!(
                p.machines.open_after_switch,
                Some((studio.clone(), "s-review".to_owned()))
            );
        });

        // With the window's machine listed alone, the overview has no such part.
        h.update(|p, _, _| p.cancel_machine_switch());
        press(&mut h, "List This Mac only");
        press(&mut h, "Needs you, 0");
        assert!(!has(&mut h, "On other machines"));
        h.update(|p, window, cx| {
            p.close_overview(window, cx);
            p.preferences.value.machines = Default::default();
            p.preferences.value.listed_machine = None;
            p.sync_machine_links(cx);
        });
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

/// In a draft, `Runs on` lists the saved machines; choosing another moves
/// the window to it and opens a draft in its copy of the project with the
/// words already typed. A project only on another machine starts a thread
/// there from its own row.
#[cfg(debug_assertions)]
#[core::prelude::v1::test]
fn a_draft_chooses_its_machine() {
    use crate::ui::{commands::Command, elsewhere::DraftWish};
    if !isolated("elsewhere::a_draft_chooses_its_machine") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-elsewhere-draft-{}", std::process::id()));
    let repo = fixture_repository(&scratch);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        let mut h = three_machines(&repo, output.as_deref(), width, height, Arc::default());
        let (mut window, mut studio) = (None, None);
        h.update(|p, _, _| {
            window = Some(p.machines.active.clone());
            studio = Some(p.preferences.value.machines.list()[1].id.clone());
        });
        let (origin, studio) = (window.unwrap(), studio.unwrap());

        // A project only on `studio` starts its thread there, in its folder.
        h.update(|p, _, _| {
            let scroll = &p.navigation.scroll;
            scroll.scroll_to_reveal_item(scroll.item_count() - 1);
        });
        press(&mut h, "New thread in site on studio");
        h.update(|p, _, _| {
            assert_eq!(p.machines.connecting.as_ref(), Some(&studio));
            assert_eq!(
                p.machines.draft_after_switch,
                Some(DraftWish {
                    machine: studio.clone(),
                    checkout: Some("/srv/site".into()),
                    text: String::new(),
                })
            );
            p.cancel_machine_switch();
            assert_eq!(p.machines.draft_after_switch, None);
            p.navigation.scroll.scroll_to(ListOffset::default());
        });

        // A draft with words in it, on the window's machine.
        h.update(|p, window, cx| {
            p.open_draft(window, cx);
            let composer = p.draft.composer.clone().unwrap();
            composer.update(cx, |composer, cx| {
                composer.type_text("Port the importer", window, cx)
            });
        });
        let frame = h.draw_a11y();
        let control = frame
            .nodes
            .iter()
            .find(|node| {
                node.path.contains("draft-machine")
                    && node
                        .label
                        .as_deref()
                        .is_some_and(|l| l.starts_with("Runs on "))
            })
            .expect("Runs on is a control in a draft");
        let center = control.bounds.center();
        super::settings_modal::click(&mut h, center.x.into(), center.y.into());
        h.update(|p, _, _| assert!(p.overlay.is_some(), "the machines are listed"));
        capture_both(&mut h, &format!("draft-machine-picker-{suffix}"));
        let frame = h.draw_a11y();
        let listed = |text: &str| {
            frame.nodes.iter().any(|node| {
                [&node.label, &node.value]
                    .into_iter()
                    .flatten()
                    .any(|found| found.contains(text))
            })
        };
        assert!(listed("studio"));
        assert!(listed("In /srv/app"));
        assert!(listed("In /work/app"));

        // Choosing `studio` starts the switch and keeps the draft to open.
        h.update(|p, window, cx| {
            p.close_overlay(false, window, cx);
            p.run_command(
                &origin,
                Command::DraftMachine(studio.clone()),
                None,
                window,
                cx,
            );
            assert_eq!(p.machines.connecting.as_ref(), Some(&studio));
            assert_eq!(
                p.machines.draft_after_switch,
                Some(DraftWish {
                    machine: studio.clone(),
                    checkout: Some("/srv/app".into()),
                    text: "Port the importer".into(),
                })
            );
            // Nothing opens while the window is still on its own machine.
            p.open_pending_machine_draft(window, cx);
            assert!(p.machines.draft_after_switch.is_some());
            assert_eq!(p.machines.active, origin);
        });

        // The machine answered: the draft opens there with the words.
        h.update(|p, window, cx| {
            p.use_machine_client(p.host_client(), studio.clone(), false, window, cx);
            p.host.connection.set_threads(studio_rows().threads);
            p.open_pending_machine_draft(window, cx);
            assert_eq!(p.machines.draft_after_switch, None);
            assert!(p.draft.open);
            assert_eq!(p.host.creation.checkout, Path::new("/srv/app"));
            let composer = p.draft.composer.clone().unwrap();
            assert_eq!(composer.read(cx).text(), "Port the importer");
        });
        capture_both(&mut h, &format!("draft-moved-machine-{suffix}"));

        // With one saved machine the header names it, and the box does not.
        h.update(|p, _, cx| {
            p.preferences.value.machines = Default::default();
            p.machines.active = p.preferences.value.machines.list()[0].id.clone();
            p.sync_machine_links(cx);
        });
        let frame = h.draw_a11y();
        assert!(!frame.nodes.iter().any(|n| n.path.contains("draft-machine")));
        assert!(
            !frame
                .nodes
                .iter()
                .any(|n| n.path.contains("message-box-machine"))
        );
    }
    std::fs::remove_dir_all(scratch).unwrap();
}
