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

/// The accessible names of the sidebar's rows, top to bottom.
#[cfg(debug_assertions)]
fn tree_labels(h: &mut Harness) -> Vec<String> {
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
        let mut h = Harness::with_host(&repo, output.as_deref(), width, height, None);
        h.connect(&repo, false);
        let build_off = Arc::new(AtomicBool::new(false));
        let off = build_off.clone();
        let own = repo.clone();
        h.update(|p, _, cx| {
            p.sidebar = true;
            p.host.connection.status.as_mut().unwrap().protocol_version = 3;
            p.navigation.collapsed.clear();
            p.preferences.value.navigation = Default::default();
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
                Transport::Tailnet { .. } if off.load(Ordering::SeqCst) => Err("No answer.".into()),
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
            let frame = h.draw_a11y();
            let heading = frame
                .nodes
                .iter()
                .find(|node| node.label.as_deref() == Some("site project, on studio"))
                .unwrap();
            let center = heading.bounds.center();
            super::settings_modal::click(&mut h, center.x.into(), center.y.into());
            let labels = tree_labels(&mut h);
            assert!(!labels.iter().any(|l| l.starts_with("Thread s-site")));
            super::settings_modal::click(&mut h, center.x.into(), center.y.into());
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
