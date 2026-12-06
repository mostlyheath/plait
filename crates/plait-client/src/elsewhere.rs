//! What the other saved machines add to a window's sidebar: the projects and
//! threads their links last listed, matched to the window's own projects
//! where a project has a copy on both.
//!
//! The window's own projects and threads are not here. The sidebar draws
//! them from its live connection, as it does with one machine.

use crate::{
    host::{ThreadSummary, workspace},
    machine_links::{Listed, Rows, hosts},
    machines::MachineId,
    navigation::{Preferences, card_order, needs_attention},
    projects::{HostId, ProjectGroup, ProjectLinks, group},
};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
};

/// Another saved machine whose host has listed its work.
#[derive(Clone, Debug)]
pub struct Machine {
    pub id: MachineId,
    /// The name the person gave it.
    pub name: String,
    /// Whether its host answered the last read. One that did not keeps the
    /// rows it listed before.
    pub online: bool,
    /// What a card reads of the machine's lists: what is unread there, and
    /// which folders are worktrees.
    pub lists: Preferences,
}

/// A thread on another machine.
#[derive(Clone, Debug)]
pub struct Thread {
    /// Index into [`Elsewhere::machines`].
    pub machine: usize,
    pub summary: ThreadSummary,
}

/// Where else a project is, and what runs there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copies {
    /// Indices into [`Elsewhere::machines`], in the saved machines' order.
    pub machines: Vec<usize>,
    /// The project's folder on each of those machines, in the same order.
    /// A machine with two copies gives the first by path.
    pub paths: Vec<PathBuf>,
    /// Indices into [`Elsewhere::threads`], in the order cards take.
    pub threads: Vec<usize>,
}

/// A project no copy of which is on the window's machine.
#[derive(Clone, Debug)]
pub struct Project {
    /// The same from one read to the next: what a fold is kept by.
    pub key: String,
    pub name: String,
    pub copies: Copies,
}

/// Everything the other machines add to one window's sidebar.
#[derive(Clone, Debug, Default)]
pub struct Elsewhere {
    pub machines: Vec<Machine>,
    pub threads: Vec<Thread>,
    /// For a project the window lists, by its folder: its copies elsewhere.
    pub shared: HashMap<PathBuf, Copies>,
    /// Projects only on other machines, in the saved machines' order and by
    /// newest activity within a machine.
    pub only: Vec<Project>,
}

impl Elsewhere {
    /// Whether no other machine lists anything, which leaves the sidebar as
    /// it is with one machine.
    pub fn is_empty(&self) -> bool {
        self.machines.is_empty()
    }

    /// The thread at `index` and the machine it is on.
    pub fn thread(&self, index: usize) -> Option<(&Thread, &Machine)> {
        let thread = self.threads.get(index)?;
        Some((thread, self.machines.get(thread.machine)?))
    }

    /// Where a thread on another machine is in `threads`.
    pub fn position(&self, machine: &MachineId, thread: &str) -> Option<usize> {
        self.threads.iter().position(|listed| {
            listed.summary.id == thread && self.machines[listed.machine].id == *machine
        })
    }

    /// The folder of a project's copy on `machine`, when it has one.
    pub fn copy_on<'a>(&self, copies: &'a Copies, machine: &MachineId) -> Option<&'a Path> {
        let at = copies
            .machines
            .iter()
            .position(|&index| self.machines.get(index).is_some_and(|m| m.id == *machine))?;
        copies.paths.get(at).map(PathBuf::as_path)
    }

    /// The other machines' names, as a project names them: `studio`,
    /// `studio, build`.
    pub fn machine_names(&self, copies: &Copies) -> String {
        copies
            .machines
            .iter()
            .filter_map(|&index| self.machines.get(index))
            .map(|machine| machine.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Which machines' rows a sidebar lists: the choice of its filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing<'a> {
    /// Every saved machine.
    All,
    /// The window's own machine alone.
    Window,
    /// One other machine alone, without moving the window to it.
    Other(&'a MachineId),
}

impl<'a> Listing<'a> {
    /// The listing for a saved choice. `listed` is the chosen machine when
    /// the choice still stands; see `Machines::listed`.
    pub fn of(listed: Option<&'a MachineId>, window: &MachineId) -> Self {
        match listed {
            None => Self::All,
            Some(id) if id == window => Self::Window,
            Some(id) => Self::Other(id),
        }
    }

    /// Whether the window's own threads, draft and automations are listed.
    pub fn own(self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

impl Elsewhere {
    /// Whether `listing` lists a project with these copies elsewhere. `here`
    /// is whether the window's machine has the project too.
    pub fn lists_project(&self, copies: Option<&Copies>, here: bool, listing: Listing) -> bool {
        match listing {
            Listing::All => true,
            Listing::Window => here,
            Listing::Other(id) => copies.is_some_and(|copies| {
                copies
                    .machines
                    .iter()
                    .any(|&index| self.machines.get(index).is_some_and(|m| m.id == *id))
            }),
        }
    }

    /// The other machines' threads that need the person, among the machines
    /// `listing` lists, in the order cards take. A thread needs the person
    /// as it does in the machine menu's count: it waits on them, failed, was
    /// interrupted, or finished unread. A machine that is not answering
    /// counts for nothing, as in the menu: what it last listed may be old.
    pub fn needing_you(&self, listing: Listing) -> Vec<usize> {
        let waits = |thread: &Thread| {
            let Some(machine) = self.machines.get(thread.machine) else {
                return false;
            };
            let listed = match listing {
                Listing::All => true,
                Listing::Window => false,
                Listing::Other(id) => machine.id == *id,
            };
            listed && machine.online && needs_attention(&thread.summary, &machine.lists.unread)
        };
        let mut found: Vec<usize> = (0..self.threads.len())
            .filter(|&index| waits(&self.threads[index]))
            .collect();
        found.sort_by_key(|&index| {
            let thread = &self.threads[index];
            let unread = &self.machines[thread.machine].lists.unread;
            let (priority, updated, id) = card_order(&thread.summary, unread);
            (priority, updated, thread.machine, id)
        });
        found
    }

    /// The other machines' threads of a project that `listing` keeps, in
    /// the order they were in.
    pub fn listed_threads(&self, copies: &Copies, listing: Listing) -> Vec<usize> {
        match listing {
            Listing::All => copies.threads.clone(),
            Listing::Window => Vec::new(),
            Listing::Other(id) => copies
                .threads
                .iter()
                .copied()
                .filter(|&index| self.thread(index).is_some_and(|(_, m)| m.id == *id))
                .collect(),
        }
    }
}

/// The window's own machine, as the sidebar already lists it.
#[derive(Clone, Copy, Debug)]
pub struct Window<'a> {
    pub machine: &'a MachineId,
    pub name: &'a str,
    /// Who the window's host says it is, when it says.
    pub host: Option<&'a workspace::HostIdentity>,
    /// The projects the sidebar lists, in its order.
    pub shown: &'a [&'a Path],
    /// What the host says of its projects, which is where a project's
    /// fingerprint comes from.
    pub projects: &'a [workspace::Project],
}

/// The window's shown projects as a host lists them. Its threads are left
/// out: only the folders are matched against the other machines'.
fn window_rows(window: &Window) -> Rows {
    let known: HashMap<&Path, &workspace::Project> = window
        .projects
        .iter()
        .map(|project| (project.path.as_path(), project))
        .collect();
    let projects = window
        .shown
        .iter()
        .map(|&path| workspace::Project {
            path: path.to_owned(),
            hidden: false,
            // Each shown project stands for itself, so what is elsewhere
            // lands on a row the sidebar draws.
            main_checkout: None,
            ..known
                .get(path)
                .map(|&known| known.clone())
                .unwrap_or_default()
        })
        .collect();
    Rows {
        host: window.host.cloned(),
        projects,
        ..Default::default()
    }
}

/// What a machine's own sidebar would list: a project it has hidden is left
/// out with its threads.
fn shown_rows(rows: &Rows) -> (Rows, Preferences) {
    let lists = Preferences {
        unread: rows.unread.clone(),
        worktrees: rows.worktrees.clone(),
        ..Default::default()
    };
    let hidden: BTreeSet<&Path> = rows
        .projects
        .iter()
        .filter(|project| project.hidden)
        .map(|project| project.path.as_path())
        .collect();
    let shown = Rows {
        thread_pins: rows.thread_pins,
        host: rows.host.clone(),
        projects: rows
            .projects
            .iter()
            .filter(|project| !project.hidden)
            .cloned()
            .collect(),
        worktrees: rows.worktrees.clone(),
        threads: rows
            .threads
            .iter()
            .filter(|thread| {
                thread.archived != Some(true)
                    && !hidden.contains(lists.project_of(&thread.checkout))
            })
            .cloned()
            .collect(),
        unread: rows.unread.clone(),
    };
    (shown, lists)
}

/// What `others` add to the window's sidebar. Give the other saved machines
/// in their saved order. One that reaches the window's own host, or a host
/// an earlier one reaches, adds nothing.
pub fn elsewhere<'a>(
    window: Window<'_>,
    others: impl IntoIterator<Item = Listed<'a>>,
) -> Elsewhere {
    let others: Vec<(Listed, Rows, Preferences)> = others
        .into_iter()
        .map(|listed| {
            let (rows, lists) = shown_rows(listed.rows);
            (listed, rows, lists)
        })
        .collect();
    if others.is_empty() {
        return Elsewhere::default();
    }
    let own = window_rows(&window);
    let listed = std::iter::once(Listed {
        machine: window.machine,
        name: window.name,
        online: true,
        rows: &own,
    })
    .chain(
        others
            .iter()
            .map(|(listed, rows, _)| Listed { rows, ..*listed }),
    );
    let mut grouped = hosts(listed);
    let (_, here) = grouped.remove(0);
    let lists: HashMap<&MachineId, &Preferences> = others
        .iter()
        .map(|(listed, _, lists)| (listed.machine, lists))
        .collect();
    let machines: Vec<Machine> = grouped
        .iter()
        .map(|(id, host)| Machine {
            id: id.clone(),
            name: host.name.clone(),
            online: host.online,
            lists: lists
                .get(id)
                .map(|&lists| lists.clone())
                .unwrap_or_default(),
        })
        .collect();
    let index_of: BTreeMap<&HostId, usize> = grouped
        .iter()
        .enumerate()
        .map(|(index, (_, host))| (&host.host, index))
        .collect();
    let mut all = vec![here.clone()];
    all.extend(grouped.iter().map(|(_, host)| host.clone()));
    let order: HashMap<&Path, usize> = window
        .shown
        .iter()
        .enumerate()
        .map(|(index, &path)| (path, index))
        .collect();

    let mut result = Elsewhere {
        machines,
        ..Default::default()
    };
    let mut only: Vec<(usize, Reverse<u64>, Project)> = Vec::new();
    for found in group(&all, &ProjectLinks::default(), None) {
        let copies = copies_of(&found, &index_of, &mut result);
        let own_copy = found
            .copies
            .iter()
            .filter(|copy| copy.host == here.host)
            .filter_map(|copy| Some((*order.get(copy.path.as_path())?, &copy.path)))
            .min();
        match own_copy {
            Some((_, path)) if copies.machines.is_empty() => {
                debug_assert!(order.contains_key(path.as_path()));
            }
            Some((_, path)) => {
                result.shared.insert(path.clone(), copies);
            }
            None => {
                let Some(&first) = copies.machines.first() else {
                    continue;
                };
                let project = Project {
                    key: found.id.0.clone(),
                    name: found.name.clone(),
                    copies,
                };
                only.push((first, Reverse(found.last_activity), project));
            }
        }
    }
    only.sort_by(|a, b| (a.0, a.1, &a.2.name, &a.2.key).cmp(&(b.0, b.1, &b.2.name, &b.2.key)));
    result.only = only.into_iter().map(|(_, _, project)| project).collect();
    result
}

/// The other machines' share of one project: who has a copy, and their
/// threads in card order. The threads are added to `result`.
fn copies_of(
    found: &ProjectGroup,
    index_of: &BTreeMap<&HostId, usize>,
    result: &mut Elsewhere,
) -> Copies {
    let mut folders: Vec<(usize, &PathBuf)> = found
        .copies
        .iter()
        .filter_map(|copy| Some((*index_of.get(&copy.host)?, &copy.path)))
        .collect();
    folders.sort_unstable();
    folders.dedup_by_key(|(machine, _)| *machine);
    let machines = folders.iter().map(|(machine, _)| *machine).collect();
    let paths = folders.iter().map(|(_, path)| (*path).clone()).collect();
    let mut threads: Vec<Thread> = found
        .threads
        .iter()
        .filter_map(|(host, thread)| {
            Some(Thread {
                machine: *index_of.get(host)?,
                summary: thread.clone(),
            })
        })
        .collect();
    threads.sort_by(|a, b| {
        let key = |thread: &'_ Thread| {
            let unread = &result.machines[thread.machine].lists.unread;
            let (priority, updated, id) = card_order(&thread.summary, unread);
            (priority, updated, thread.machine, id.to_owned())
        };
        key(a).cmp(&key(b))
    });
    let first = result.threads.len();
    result.threads.extend(threads);
    Copies {
        machines,
        paths,
        threads: (first..result.threads.len()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::ThreadStatus;
    use plait_protocol::host::git::Fingerprint;

    fn id(name: &str) -> MachineId {
        MachineId::new(name).unwrap()
    }

    fn project(path: &str, root: &str) -> workspace::Project {
        workspace::Project {
            path: path.into(),
            vcs: Some("git".into()),
            fingerprint: Some(Fingerprint {
                roots: vec![root.into()],
                remote: None,
            }),
            ..Default::default()
        }
    }

    fn thread(id: &str, checkout: &str, updated_at: u64) -> ThreadSummary {
        ThreadSummary {
            id: id.into(),
            checkout: checkout.into(),
            updated_at: Some(updated_at),
            ..Default::default()
        }
    }

    fn rows(host: &str, projects: Vec<workspace::Project>, threads: Vec<ThreadSummary>) -> Rows {
        Rows {
            host: Some(workspace::HostIdentity {
                id: host.into(),
                name: format!("{host}.example"),
                platform: "linux".into(),
            }),
            projects,
            threads,
            ..Default::default()
        }
    }

    fn listed<'a>(machine: &'a MachineId, name: &'a str, rows: &'a Rows) -> Listed<'a> {
        Listed {
            machine,
            name,
            online: true,
            rows,
        }
    }

    struct Here {
        machine: MachineId,
        host: workspace::HostIdentity,
        projects: Vec<workspace::Project>,
    }

    impl Here {
        fn new(projects: Vec<workspace::Project>) -> Self {
            Self {
                machine: id("laptop"),
                host: workspace::HostIdentity {
                    id: "h-laptop".into(),
                    name: "laptop.example".into(),
                    platform: "macos".into(),
                },
                projects,
            }
        }

        fn sees<'a>(&self, others: impl IntoIterator<Item = Listed<'a>>) -> Elsewhere {
            let shown: Vec<&Path> = self
                .projects
                .iter()
                .map(|project| project.path.as_path())
                .collect();
            elsewhere(
                Window {
                    machine: &self.machine,
                    name: "Laptop",
                    host: Some(&self.host),
                    shown: &shown,
                    projects: &self.projects,
                },
                others,
            )
        }
    }

    fn ids(found: &Elsewhere, copies: &Copies) -> Vec<String> {
        copies
            .threads
            .iter()
            .map(|&index| {
                let (thread, machine) = found.thread(index).unwrap();
                format!("{}:{}", machine.id.as_str(), thread.summary.id)
            })
            .collect()
    }

    #[test]
    fn one_saved_machine_adds_nothing() {
        let here = Here::new(vec![project("/home/dev/app", "root-app")]);
        let found = here.sees([]);
        assert!(found.is_empty());
        assert!(found.shared.is_empty());
        assert!(found.only.is_empty());
        assert!(found.threads.is_empty());
    }

    #[test]
    fn a_copy_elsewhere_joins_its_project_and_a_project_only_elsewhere_follows() {
        let here = Here::new(vec![
            project("/home/dev/app", "root-app"),
            project("/home/dev/notes", "root-notes"),
        ]);
        let (studio, build) = (id("studio"), id("build"));
        let on_studio = rows(
            "h-studio",
            vec![
                project("/srv/app", "root-app"),
                project("/srv/site", "root-site"),
            ],
            vec![
                thread("older", "/srv/app", 3),
                thread("newer", "/srv/app", 8),
                thread("site", "/srv/site", 5),
            ],
        );
        let on_build = rows(
            "h-build",
            vec![
                project("/work/app", "root-app"),
                project("/work/tools", "root-tools"),
            ],
            vec![
                thread("ci", "/work/app", 6),
                thread("tool", "/work/tools", 9),
            ],
        );
        let found = here.sees([
            listed(&studio, "Studio", &on_studio),
            listed(&build, "Build", &on_build),
        ]);

        assert_eq!(
            found
                .machines
                .iter()
                .map(|machine| machine.name.as_str())
                .collect::<Vec<_>>(),
            ["Studio", "Build"]
        );
        // The shared project names both machines and lists their threads,
        // newest first, as cards are ordered.
        let app = &found.shared[Path::new("/home/dev/app")];
        assert_eq!(found.machine_names(app), "Studio, Build");
        assert_eq!(
            ids(&found, app),
            ["studio:newer", "build:ci", "studio:older"]
        );
        // A project with no copy elsewhere is as it was.
        assert!(!found.shared.contains_key(Path::new("/home/dev/notes")));
        // Where each copy is, for a draft that moves to its machine.
        assert_eq!(found.copy_on(app, &studio), Some(Path::new("/srv/app")));
        assert_eq!(found.copy_on(app, &build), Some(Path::new("/work/app")));
        assert_eq!(found.copy_on(&found.only[0].copies, &build), None);
        assert_eq!(
            found.copy_on(&found.only[1].copies, &build),
            Some(Path::new("/work/tools"))
        );

        // Projects only elsewhere follow in the saved machines' order.
        assert_eq!(
            found
                .only
                .iter()
                .map(|project| (project.name.as_str(), found.machine_names(&project.copies)))
                .collect::<Vec<_>>(),
            [("site", "Studio".to_owned()), ("tools", "Build".to_owned())]
        );
        assert_eq!(ids(&found, &found.only[0].copies), ["studio:site"]);
        assert_eq!(found.only[0].key, "git:root-site");
        assert_eq!(
            found.position(&build, "tool"),
            Some(found.only[1].copies.threads[0])
        );
        assert_eq!(found.position(&studio, "tool"), None);
    }

    #[test]
    fn a_listing_keeps_one_machine_or_all() {
        let here = Here::new(vec![
            project("/home/dev/app", "root-app"),
            project("/home/dev/notes", "root-notes"),
        ]);
        let (studio, build) = (id("studio"), id("build"));
        let on_studio = rows(
            "h-studio",
            vec![
                project("/srv/app", "root-app"),
                project("/srv/site", "root-site"),
            ],
            vec![
                thread("s-app", "/srv/app", 3),
                thread("s-site", "/srv/site", 5),
            ],
        );
        let on_build = rows(
            "h-build",
            vec![project("/work/app", "root-app")],
            vec![thread("b-app", "/work/app", 6)],
        );
        let found = here.sees([
            listed(&studio, "Studio", &on_studio),
            listed(&build, "Build", &on_build),
        ]);
        let app = &found.shared[Path::new("/home/dev/app")];
        let site = &found.only[0].copies;
        let kept = |copies: &Copies, listing| {
            let kept = Copies {
                threads: found.listed_threads(copies, listing),
                ..Default::default()
            };
            ids(&found, &kept)
        };

        let all = Listing::of(None, &here.machine);
        assert_eq!(all, Listing::All);
        assert!(all.own());
        assert_eq!(kept(app, all), ["build:b-app", "studio:s-app"]);
        assert!(found.lists_project(None, true, all));
        assert!(found.lists_project(Some(site), false, all));

        // The window's own machine alone: nothing of another machine.
        let window = Listing::of(Some(&here.machine), &here.machine);
        assert_eq!(window, Listing::Window);
        assert!(window.own());
        assert!(kept(app, window).is_empty());
        assert!(found.lists_project(Some(app), true, window));
        assert!(!found.lists_project(Some(site), false, window));

        // One other machine alone: its copies and its threads, and none of
        // the window's own.
        let only_build = Listing::of(Some(&build), &here.machine);
        assert!(!only_build.own());
        assert_eq!(kept(app, only_build), ["build:b-app"]);
        assert!(found.lists_project(Some(app), true, only_build));
        assert!(!found.lists_project(Some(site), false, only_build));
        assert!(!found.lists_project(None, true, only_build), "not on build");
        let only_studio = Listing::Other(&studio);
        assert_eq!(kept(app, only_studio), ["studio:s-app"]);
        assert_eq!(kept(site, only_studio), ["studio:s-site"]);
        assert!(found.lists_project(Some(site), false, only_studio));
    }

    #[test]
    fn what_waits_on_other_machines_is_counted_as_the_menu_counts_it() {
        let here = Here::new(vec![project("/home/dev/app", "root-app")]);
        let (studio, build) = (id("studio"), id("build"));
        let with_status = |id: &str, checkout: &str, at: u64, status| ThreadSummary {
            status,
            ..thread(id, checkout, at)
        };
        let mut on_studio = rows(
            "h-studio",
            vec![
                project("/srv/app", "root-app"),
                project("/srv/site", "root-site"),
            ],
            vec![
                with_status("working", "/srv/app", 9, ThreadStatus::Running),
                with_status("failed", "/srv/site", 4, ThreadStatus::Error),
                thread("finished", "/srv/app", 6),
                thread("read", "/srv/app", 7),
            ],
        );
        on_studio.unread.insert("finished".into());
        let on_build = rows(
            "h-build",
            vec![project("/work/app", "root-app")],
            vec![with_status(
                "approval",
                "/work/app",
                2,
                ThreadStatus::AwaitingApproval,
            )],
        );
        let waiting = |found: &Elsewhere, listing| {
            let kept = Copies {
                threads: found.needing_you(listing),
                ..Default::default()
            };
            ids(found, &kept)
        };
        let found = here.sees([
            listed(&studio, "Studio", &on_studio),
            listed(&build, "Build", &on_build),
        ]);
        // Approvals first, then failures, then what finished unread.
        assert_eq!(
            waiting(&found, Listing::All),
            ["build:approval", "studio:failed", "studio:finished"]
        );
        assert!(waiting(&found, Listing::Window).is_empty());
        assert_eq!(waiting(&found, Listing::Other(&build)), ["build:approval"]);
        assert_eq!(
            waiting(&found, Listing::Other(&studio)),
            ["studio:failed", "studio:finished"]
        );

        // A machine that stopped answering counts for nothing.
        let off = Listed {
            online: false,
            ..listed(&studio, "Studio", &on_studio)
        };
        let found = here.sees([off, listed(&build, "Build", &on_build)]);
        assert_eq!(waiting(&found, Listing::All), ["build:approval"]);
    }

    #[test]
    fn what_needs_the_person_is_first_and_a_hidden_project_is_left_out() {
        let here = Here::new(vec![project("/home/dev/app", "root-app")]);
        let studio = id("studio");
        let mut hidden = project("/srv/old", "root-old");
        hidden.hidden = true;
        let mut waiting = thread("waiting", "/srv/app", 1);
        waiting.status = ThreadStatus::AwaitingApproval;
        let mut archived = thread("archived", "/srv/app", 9);
        archived.archived = Some(true);
        let mut on_studio = rows(
            "h-studio",
            vec![project("/srv/app", "root-app"), hidden],
            vec![
                thread("recent", "/srv/app", 7),
                waiting,
                thread("finished", "/srv/app", 2),
                thread("in-tree", "/srv/trees/fix", 4),
                thread("gone", "/srv/old", 8),
                archived,
            ],
        );
        on_studio.unread.insert("finished".into());
        on_studio.worktrees.insert(
            "/srv/trees/fix".into(),
            crate::navigation::WorktreeOf {
                main: "/srv/app".into(),
                branch: "fix".into(),
                ..Default::default()
            },
        );
        let found = here.sees([listed(&studio, "Studio", &on_studio)]);
        let app = &found.shared[Path::new("/home/dev/app")];
        assert_eq!(
            ids(&found, app),
            [
                "studio:waiting",
                "studio:finished",
                "studio:recent",
                "studio:in-tree"
            ]
        );
        // The hidden project is not listed, and nor is its thread.
        assert!(found.only.is_empty());
        assert_eq!(found.threads.len(), 4);
        // A card can say what is unread there and which thread has a worktree.
        let lists = &found.machines[0].lists;
        assert!(lists.unread.contains("finished"));
        assert_eq!(
            lists.worktree(Path::new("/srv/trees/fix")).unwrap().branch,
            "fix"
        );
    }

    #[test]
    fn a_second_entry_to_a_host_adds_nothing_and_a_machine_that_is_off_keeps_its_rows() {
        let here = Here::new(vec![project("/home/dev/app", "root-app")]);
        let (mirror, studio, direct) = (id("mirror"), id("studio"), id("direct"));
        // An entry that reaches the window's own host.
        let own_again = rows(
            "h-laptop",
            vec![project("/home/dev/app", "root-app")],
            vec![thread("mine", "/home/dev/app", 4)],
        );
        let on_studio = rows(
            "h-studio",
            vec![project("/srv/app", "root-app")],
            vec![thread("theirs", "/srv/app", 5)],
        );
        let off = Listed {
            online: false,
            ..listed(&studio, "Studio", &on_studio)
        };
        let found = here.sees([
            listed(&mirror, "Mirror", &own_again),
            off,
            listed(&direct, "Studio direct", &on_studio),
        ]);
        assert_eq!(found.machines.len(), 1);
        assert_eq!(found.machines[0].id, studio);
        assert!(!found.machines[0].online);
        let app = &found.shared[Path::new("/home/dev/app")];
        assert_eq!(ids(&found, app), ["studio:theirs"]);
        assert_eq!(found.machine_names(app), "Studio");
    }

    #[test]
    fn a_project_the_window_does_not_show_is_listed_as_elsewhere() {
        // The window's host knows the project, but its sidebar hides it.
        let here = Here {
            projects: vec![project("/home/dev/app", "root-app")],
            ..Here::new(Vec::new())
        };
        let studio = id("studio");
        let on_studio = rows(
            "h-studio",
            vec![project("/srv/app", "root-app")],
            vec![thread("theirs", "/srv/app", 5)],
        );
        let found = elsewhere(
            Window {
                machine: &here.machine,
                name: "Laptop",
                host: Some(&here.host),
                shown: &[],
                projects: &here.projects,
            },
            [listed(&studio, "Studio", &on_studio)],
        );
        assert!(found.shared.is_empty());
        assert_eq!(found.only.len(), 1);
        assert_eq!(found.only[0].name, "app");
        assert_eq!(ids(&found, &found.only[0].copies), ["studio:theirs"]);

        // Two of the window's folders are copies of one repository: what is
        // elsewhere lands on the first the sidebar lists.
        let two = Here::new(vec![
            project("/home/dev/app-two", "root-app"),
            project("/home/dev/app", "root-app"),
        ]);
        let found = two.sees([listed(&studio, "Studio", &on_studio)]);
        assert_eq!(found.shared.len(), 1);
        assert!(found.shared.contains_key(Path::new("/home/dev/app-two")));
        assert!(found.only.is_empty());
    }
}
