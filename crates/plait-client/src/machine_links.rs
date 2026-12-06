//! What Plait knows about each saved machine from the link it keeps to it:
//! whether its host answers, and what that host is doing. The machine menu
//! draws this, so a person sees every machine without switching to it.
//!
//! A link also keeps the host's projects and threads as it last listed
//! them, so the sidebar can list every machine's work.
//!
//! A link is a background loop owned by the desktop. This module holds what
//! the loop reports and decides when it reads again; it starts nothing.

use crate::{
    host::{self, Client, ThreadSummary, workspace},
    machines::{MachineId, Transport},
    navigation::{WorktreeOf, machine_activity, needs_me_count},
    projects::{HostId, HostProjects},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    time::Duration,
};

/// How many threads a link counts from: the newest, as the sidebar lists.
const THREADS_READ: u32 = 200;

/// How often a reachable machine is read again.
pub const REFRESH: Duration = Duration::from_secs(20);
/// The wait after a first failure. It doubles with each one after.
pub const FIRST_RETRY: Duration = Duration::from_secs(5);
/// The longest a link waits before trying a machine that is off.
pub const LAST_RETRY: Duration = Duration::from_secs(300);

/// What a machine's host reports about its work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub working: usize,
    pub need_you: usize,
    /// `None` when the host has no automations to ask about.
    pub automations: Option<usize>,
}

/// One answer from a machine's host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub counts: Counts,
    /// The host's version, when it says.
    pub host_version: Option<String>,
}

/// What a host lists, kept for the sidebar: who the host is, and its
/// projects and threads as it last answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub thread_pins: bool,
    /// The host's own identity. `None` from a host too old to have a
    /// workspace, which lists its threads and nothing else.
    pub host: Option<workspace::HostIdentity>,
    pub projects: Vec<workspace::Project>,
    pub worktrees: BTreeMap<PathBuf, WorktreeOf>,
    /// The newest threads, as many as a link reads.
    pub threads: Vec<ThreadSummary>,
    pub unread: BTreeSet<String>,
}

/// One read of a machine's host: what its row says, and what it lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub reading: Reading,
    pub rows: Rows,
}

impl From<Reading> for Answer {
    /// An answer that lists nothing: the counts alone.
    fn from(reading: Reading) -> Self {
        Self {
            reading,
            rows: Rows::default(),
        }
    }
}

/// What is known about one machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Report {
    /// Not asked yet, or asked and not answered yet.
    #[default]
    Checking,
    Reachable(Reading),
    /// The reason, as the connection gave it.
    Unreachable(String),
}

#[derive(Debug)]
struct Entry {
    epoch: u64,
    transport: Transport,
    report: Report,
    /// What the host last listed. A read that fails leaves it, so a machine
    /// that stops answering keeps its rows; they go with the link.
    rows: Option<Rows>,
    failures: u32,
}

/// The links to the saved machines other than the window's own, keyed by
/// machine. A reply carries the epoch its link was started with, so one from
/// a link that was replaced or dropped changes nothing.
#[derive(Debug, Default)]
pub struct MachineLinks {
    entries: BTreeMap<MachineId, Entry>,
    epochs: u64,
    /// Counts the changes to what the links list. See [`Self::revision`].
    revision: u64,
}

impl MachineLinks {
    /// Brings the links in line with `wanted`, the machines to watch and
    /// how each is reached. Returns the links to start: machines not
    /// watched before, and ones whose connection changed. A machine no
    /// longer wanted is forgotten, which ends its link at its next reply.
    pub fn sync<'a>(
        &mut self,
        wanted: impl IntoIterator<Item = (&'a MachineId, &'a Transport)>,
    ) -> Vec<(MachineId, Transport, u64)> {
        let wanted: BTreeMap<&MachineId, &Transport> = wanted.into_iter().collect();
        let listed = |entries: &BTreeMap<MachineId, Entry>| {
            entries
                .values()
                .filter(|entry| entry.rows.is_some())
                .count()
        };
        let before = listed(&self.entries);
        self.entries.retain(|id, _| wanted.contains_key(id));
        let mut start = Vec::new();
        for (id, transport) in wanted {
            if self
                .entries
                .get(id)
                .is_some_and(|entry| entry.transport == *transport)
            {
                continue;
            }
            self.epochs += 1;
            self.entries.insert(
                id.clone(),
                Entry {
                    epoch: self.epochs,
                    transport: transport.clone(),
                    report: Report::Checking,
                    rows: None,
                    failures: 0,
                },
            );
            start.push((id.clone(), transport.clone(), self.epochs));
        }
        // A dropped or replaced link took its rows with it.
        if listed(&self.entries) != before {
            self.revision += 1;
        }
        start
    }

    /// Whether the link started with `epoch` is still the one for `id`.
    pub fn current(&self, id: &MachineId, epoch: u64) -> bool {
        self.entries
            .get(id)
            .is_some_and(|entry| entry.epoch == epoch)
    }

    /// Records one read. Returns how long the link waits before the next,
    /// or `None` when the link is no longer wanted and must stop.
    pub fn record(
        &mut self,
        id: &MachineId,
        epoch: u64,
        result: Result<Answer, String>,
    ) -> Option<Duration> {
        let entry = self
            .entries
            .get_mut(id)
            .filter(|entry| entry.epoch == epoch)?;
        let was_online = matches!(entry.report, Report::Reachable(_));
        match result {
            Ok(answer) => {
                entry.failures = 0;
                entry.report = Report::Reachable(answer.reading);
                if !was_online || entry.rows.as_ref() != Some(&answer.rows) {
                    self.revision += 1;
                }
                entry.rows = Some(answer.rows);
            }
            Err(reason) => {
                entry.failures = entry.failures.saturating_add(1);
                entry.report = Report::Unreachable(reason);
                // Its rows stay, drawn as a machine that is not answering.
                if was_online && entry.rows.is_some() {
                    self.revision += 1;
                }
            }
        }
        Some(wait_after(entry.failures))
    }

    /// What is known about `id`. A machine with no link is still `Checking`.
    pub fn report(&self, id: &MachineId) -> &Report {
        static CHECKING: Report = Report::Checking;
        self.entries
            .get(id)
            .map_or(&CHECKING, |entry| &entry.report)
    }

    /// What `id`'s host last listed: `None` until its link first answers,
    /// and again once the link is dropped or replaced.
    pub fn rows(&self, id: &MachineId) -> Option<&Rows> {
        self.entries.get(id)?.rows.as_ref()
    }

    pub fn pin_target(&self, machine: &MachineId, thread: &str) -> Option<(u64, Transport, bool)> {
        let entry = self.entries.get(machine)?;
        let rows = entry.rows.as_ref()?;
        if !rows.thread_pins || !matches!(entry.report, Report::Reachable(_)) {
            return None;
        }
        let row = rows
            .threads
            .iter()
            .find(|row| row.id == thread && row.archived != Some(true))?;
        Some((entry.epoch, entry.transport.clone(), !row.pinned))
    }

    /// Restart polling after a write so an in-flight read cannot replace its reply.
    pub fn confirm_pin(
        &mut self,
        machine: &MachineId,
        epoch: u64,
        snapshot: &host::Snapshot,
    ) -> Option<u64> {
        let entry = self.entries.get_mut(machine).filter(|e| e.epoch == epoch)?;
        let thread = entry
            .rows
            .as_mut()?
            .threads
            .iter_mut()
            .find(|t| t.id == snapshot.id && t.checkout == snapshot.checkout)?;
        thread.pinned = snapshot.pinned;
        thread.pinned_at = snapshot.pinned_at;
        self.revision += 1;
        self.epochs += 1;
        entry.epoch = self.epochs;
        Some(entry.epoch)
    }

    /// The rows kept for `id` as the sidebar lists them, under the name the
    /// person gave the machine. `online` is whether its last read answered.
    pub fn listed<'a>(&'a self, id: &'a MachineId, name: &'a str) -> Option<Listed<'a>> {
        let entry = self.entries.get(id)?;
        Some(Listed {
            machine: id,
            name,
            online: matches!(entry.report, Report::Reachable(_)),
            rows: entry.rows.as_ref()?,
        })
    }

    /// A count that moves whenever what the links list changes: a machine's
    /// rows, whether it answers, or a link that took its rows away. A view
    /// that draws the rows rebuilds them when it moves, and not otherwise.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether anything is watched.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A saved machine and what its host lists.
#[derive(Clone, Copy, Debug)]
pub struct Listed<'a> {
    pub machine: &'a MachineId,
    /// The saved machine's name, which is what the sidebar calls it.
    pub name: &'a str,
    pub online: bool,
    pub rows: &'a Rows,
}

impl Listed<'_> {
    /// The host these rows are from. A host too old to say who it is
    /// stands for itself, under its saved machine.
    fn host(&self) -> HostId {
        match &self.rows.host {
            Some(host) => HostId(host.id.clone()),
            None => HostId(format!("machine:{}", self.machine.as_str())),
        }
    }
}

/// The hosts to group into one sidebar, with the saved machine each is
/// listed under. Two saved machines that reach one host are one machine:
/// the first given stands for it, so give the window's own machine first
/// and the rest in their saved order.
pub fn hosts<'a>(listed: impl IntoIterator<Item = Listed<'a>>) -> Vec<(MachineId, HostProjects)> {
    let mut seen = BTreeSet::new();
    listed
        .into_iter()
        .filter_map(|machine| {
            let host = machine.host();
            seen.insert(host.clone()).then(|| {
                let projects = HostProjects {
                    host,
                    name: machine.name.to_owned(),
                    online: machine.online,
                    projects: machine.rows.projects.clone(),
                    threads: machine.rows.threads.clone(),
                    worktrees: machine.rows.worktrees.clone(),
                };
                (machine.machine.clone(), projects)
            })
        })
        .collect()
}

/// What a list of threads counts to, the way the sidebar counts its own:
/// a thread needs the person when it waits on them, failed, was interrupted,
/// or finished unread.
pub fn counts(
    threads: &[ThreadSummary],
    unread: &BTreeSet<String>,
    automations: Option<usize>,
) -> Counts {
    Counts {
        working: machine_activity(threads, unread).working,
        need_you: needs_me_count(threads, unread),
        automations,
    }
}

/// Reads one machine's host over `client`: its threads, its workspace, its
/// automations, and its version. Older pins are fetched in pages. Call it on a
/// background executor. A host too old to have a workspace or automations
/// answers the rest, and counts and lists nothing for what it lacks.
pub fn read(client: &Client) -> Result<Answer, host::Error> {
    let info = host::release::host_info(client).ok().flatten();
    let pins = info.as_ref().is_some_and(|info| info.thread_pins());
    let agents = info.as_ref().is_some_and(|info| info.thread_agents());
    let page: host::ThreadsPage = client.send(
        &host::Request::list_threads_page(None, Some(THREADS_READ), None, false)
            .with_thread_fields(pins, agents),
    )?;
    let mut rows = match host::workspace::view(client) {
        Ok(view) => rows_of(view),
        Err(error) if host::workspace::needs_host_update(&error) => Rows::default(),
        Err(error) => return Err(error),
    };
    rows.thread_pins = pins;
    rows.threads = page.threads;
    if pins {
        read_older_pins(client, &mut rows.threads, page.next_cursor, agents)?;
    }
    let automations = host::automations::list(client)?.map(|list| list.len());
    // The version is a detail of the row, never a reason to call it off.
    let host_version = info.and_then(|info| info.release);
    let reading = Reading {
        counts: counts(&rows.threads, &rows.unread, automations),
        host_version,
    };
    Ok(Answer { reading, rows })
}

/// Other machines usually list their newest page. Keep older pinned rows visible too.
fn read_older_pins(
    client: &Client,
    threads: &mut Vec<ThreadSummary>,
    mut next: Option<String>,
    agents: bool,
) -> Result<(), host::Error> {
    let mut cursors = BTreeSet::new();
    while let Some(cursor) = next {
        if !cursors.insert(cursor.clone()) || threads.len() >= 20_000 {
            return Err(host::Error::Protocol(
                "Pinned thread listing exceeded its pagination limit.".into(),
            ));
        }
        let page: host::ThreadsPage = client.send(
            &host::Request::older_pins_page(THREADS_READ, cursor).with_thread_fields(true, agents),
        )?;
        crate::navigation::merge_threads(threads, page.threads).map_err(host::Error::Protocol)?;
        next = page.next_cursor;
    }
    Ok(())
}

/// What a host's workspace lists, without its threads.
fn rows_of(view: workspace::View) -> Rows {
    Rows {
        thread_pins: false,
        host: Some(view.host),
        projects: view.projects,
        worktrees: view
            .worktrees
            .iter()
            .map(|tree| (tree.folder.clone(), WorktreeOf::from(tree)))
            .collect(),
        threads: Vec::new(),
        unread: view
            .seen
            .into_iter()
            .filter(|seen| seen.unread)
            .map(|seen| seen.thread_id)
            .collect(),
    }
}

/// The wait before the next read: the refresh interval after an answer, and
/// a wait that doubles from `FIRST_RETRY` to `LAST_RETRY` while a machine
/// stays off, so one that is asleep costs a try every five minutes.
pub fn wait_after(failures: u32) -> Duration {
    match failures {
        0 => REFRESH,
        failures => {
            let doubled = FIRST_RETRY.saturating_mul(1 << (failures - 1).min(16));
            doubled.min(LAST_RETRY)
        }
    }
}

/// One part of what a row says under a machine's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// Drawn in sand: something there waits for the person.
    pub needs_you: bool,
}

fn word(text: impl Into<String>) -> Word {
    Word {
        text: text.into(),
        needs_you: false,
    }
}

/// `1 automation`, `3 automations`.
fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// What a host's counts say: `2 working`, `1 needs you`, `3 automations`.
/// A count of zero is left out; a host doing nothing says `Idle`.
pub fn counts_words(counts: Counts) -> Vec<Word> {
    let mut words = Vec::new();
    if counts.working > 0 {
        words.push(word(format!("{} working", counts.working)));
    }
    if counts.need_you > 0 {
        words.push(Word {
            text: counted(counts.need_you, "needs you", "need you"),
            needs_you: true,
        });
    }
    if let Some(automations) = counts.automations.filter(|count| *count > 0) {
        words.push(word(counted(automations, "automation", "automations")));
    }
    if words.is_empty() {
        words.push(word("Idle"));
    }
    words
}

/// What a row says under a machine's name. The window's own machine says
/// `This window` first, and `Offline` when its host is gone, as the control
/// at the top of the sidebar does.
pub fn row_words(report: &Report, this_window: bool) -> Vec<Word> {
    let mut words = Vec::new();
    if this_window {
        words.push(word("This window"));
    }
    match report {
        Report::Checking => words.push(word("Checking…")),
        Report::Unreachable(_) if this_window => words.push(word("Offline")),
        Report::Unreachable(_) => words.push(word("Not reachable")),
        Report::Reachable(reading) => words.extend(counts_words(reading.counts)),
    }
    words
}

/// The row's words as one line, for an accessible name.
pub fn row_line(words: &[Word]) -> String {
    words
        .iter()
        .map(|word| word.text.as_str())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// The saved machines a typed filter keeps, by position. Every word typed
/// must be in the machine's name or its address, in any case. Nothing typed
/// keeps them all.
pub fn filter<'a>(
    machines: impl IntoIterator<Item = (&'a str, &'a str)>,
    typed: &str,
) -> Vec<usize> {
    let wanted: Vec<String> = typed.split_whitespace().map(str::to_lowercase).collect();
    machines
        .into_iter()
        .enumerate()
        .filter(|(_, (name, address))| {
            let (name, address) = (name.to_lowercase(), address.to_lowercase());
            wanted
                .iter()
                .all(|part| name.contains(part) || address.contains(part))
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> MachineId {
        MachineId::new(name).unwrap()
    }

    fn tailnet(port: u16) -> Transport {
        Transport::Tailnet {
            host: "build".into(),
            port,
        }
    }

    fn reading(working: usize, need_you: usize, automations: Option<usize>) -> Reading {
        Reading {
            counts: Counts {
                working,
                need_you,
                automations,
            },
            host_version: Some("0.1.0".into()),
        }
    }

    fn answer(working: usize, need_you: usize, automations: Option<usize>) -> Answer {
        reading(working, need_you, automations).into()
    }

    fn thread(id: &str, checkout: &str, updated_at: u64) -> ThreadSummary {
        ThreadSummary {
            id: id.into(),
            checkout: checkout.into(),
            updated_at: Some(updated_at),
            ..Default::default()
        }
    }

    /// A host that lists one repository, a copy of the one every host has.
    fn rows(host: Option<&str>, path: &str, threads: &[(&str, u64)]) -> Rows {
        Rows {
            host: host.map(|id| workspace::HostIdentity {
                id: id.into(),
                name: format!("{id}.example"),
                platform: "linux".into(),
            }),
            projects: vec![workspace::Project {
                path: path.into(),
                vcs: Some("git".into()),
                fingerprint: Some(plait_protocol::host::git::Fingerprint {
                    roots: vec!["root".into()],
                    remote: None,
                }),
                ..Default::default()
            }],
            threads: threads
                .iter()
                .map(|(id, updated_at)| thread(id, path, *updated_at))
                .collect(),
            ..Default::default()
        }
    }

    fn listing(rows: Rows) -> Answer {
        Answer {
            reading: reading(0, 0, None),
            rows,
        }
    }

    #[test]
    fn a_link_starts_once_and_again_when_its_connection_changes() {
        let (studio, build) = (id("studio"), id("build"));
        let (local, there) = (Transport::Local, tailnet(7744));
        let mut links = MachineLinks::default();
        assert!(links.is_empty());
        let started = links.sync([(&studio, &local), (&build, &there)]);
        assert_eq!(started.len(), 2);
        assert_eq!(links.report(&build), &Report::Checking);
        // Nothing changed: nothing starts again.
        assert!(links.sync([(&studio, &local), (&build, &there)]).is_empty());

        // An edited connection replaces the link; the old one's reply is dropped.
        let old = started.iter().find(|link| link.0 == build).unwrap().2;
        let moved = tailnet(7745);
        let restarted = links.sync([(&studio, &local), (&build, &moved)]);
        assert_eq!(restarted.len(), 1);
        assert_eq!(restarted[0].1, moved);
        assert!(!links.current(&build, old));
        assert_eq!(links.record(&build, old, Ok(answer(4, 0, None))), None);
        assert_eq!(links.report(&build), &Report::Checking);
        assert!(links.current(&build, restarted[0].2));
    }

    #[test]
    fn a_machine_that_is_dropped_ends_its_link() {
        let (studio, build) = (id("studio"), id("build"));
        let (local, there) = (Transport::Local, tailnet(7744));
        let mut links = MachineLinks::default();
        let started = links.sync([(&studio, &local), (&build, &there)]);
        let epoch = started.iter().find(|link| link.0 == build).unwrap().2;
        assert!(
            links
                .record(&build, epoch, Ok(answer(1, 0, None)))
                .is_some()
        );

        // The window moved to `build`, so only `studio` is watched now.
        assert!(links.sync([(&studio, &local)]).is_empty());
        assert_eq!(links.record(&build, epoch, Ok(answer(1, 0, None))), None);
        assert_eq!(links.report(&build), &Report::Checking);

        // Watched again later, it starts fresh with a new epoch.
        let again = links.sync([(&studio, &local), (&build, &there)]);
        assert_eq!(again.len(), 1);
        assert!(again[0].2 > epoch);
        assert!(!links.current(&build, epoch));
    }

    #[test]
    fn a_machine_that_stays_off_is_tried_less_often() {
        let build = id("build");
        let there = tailnet(7744);
        let mut links = MachineLinks::default();
        let epoch = links.sync([(&build, &there)])[0].2;
        let mut waits = Vec::new();
        for _ in 0..9 {
            waits.push(
                links
                    .record(&build, epoch, Err("No answer.".into()))
                    .unwrap()
                    .as_secs(),
            );
        }
        assert_eq!(waits, [5, 10, 20, 40, 80, 160, 300, 300, 300]);
        assert_eq!(
            links.report(&build),
            &Report::Unreachable("No answer.".into())
        );

        // One answer and it is read at the usual pace again.
        assert_eq!(
            links.record(&build, epoch, Ok(answer(0, 0, Some(0)))),
            Some(REFRESH)
        );
        assert_eq!(
            links.record(&build, epoch, Err("No answer.".into())),
            Some(FIRST_RETRY)
        );
        assert_eq!(wait_after(u32::MAX), LAST_RETRY);
    }

    #[test]
    fn counts_are_the_sidebars_own() {
        use host::ThreadStatus::*;
        let thread = |id: &str, status| ThreadSummary {
            id: id.into(),
            checkout: "/repo".into(),
            status,
            ..Default::default()
        };
        let mut archived = thread("archived", Running);
        archived.archived = Some(true);
        let threads = [
            thread("working", Running),
            thread("also-working", Running),
            thread("approval", AwaitingApproval),
            thread("failed", Error),
            thread("finished", Idle),
            thread("read", Idle),
            archived,
        ];
        let unread = BTreeSet::from(["finished".to_owned()]);
        assert_eq!(
            counts(&threads, &unread, Some(2)),
            Counts {
                working: 2,
                need_you: 3,
                automations: Some(2),
            }
        );
        assert_eq!(counts(&[], &unread, None), Counts::default());
    }

    #[cfg(feature = "test-host")]
    #[test]
    fn a_host_is_read_in_four_requests_and_an_older_one_in_what_it_has() {
        use serde_json::json;
        use std::sync::{Arc, Mutex};
        let thread = |id: &str, status: &str| json!({"id": id, "checkout": "/repo", "model": {"provider": "p", "model_id": "m"}, "status": status, "created_at": 1, "updated_at": 2, "archived": false});
        let asked = Arc::new(Mutex::new(Vec::new()));
        let host = |old: bool, asked: Arc<Mutex<Vec<String>>>| {
            Client::with_test_reads(move |request| {
                let op = request["op"].as_str().unwrap_or_default().to_owned();
                asked.lock().unwrap().push(op.clone());
                let unknown = json!({"ok": false, "error": {"code": "invalid_request", "message": "Unknown operation."}});
                match op.as_str() {
                    "list_threads" => {
                        assert_eq!(request["limit"], 200);
                        assert_eq!(request["protocol_version"], 3);
                        json!({"ok": true, "result": {"threads": [thread("a", "running"), thread("b", "awaiting_approval"), thread("c", "idle")], "next_cursor": null}})
                    }
                    _ if old => unknown,
                    "workspace_view" => {
                        json!({"ok": true, "result": {"schema": 1, "host": {"id": "h", "name": "studio", "platform": "linux"}, "revision": 4, "projects": [{"path": "/repo", "hidden": false}], "worktrees": [{"folder": "/trees/fix", "main": "/repo", "branch": "fix", "creation_id": null, "identity": null}], "seen": [{"thread_id": "c", "updated_at": 2, "state": "idle", "unread": true}]}})
                    }
                    "list_automations" => json!({"ok": true, "result": {"automations": []}}),
                    _ => unknown,
                }
            })
        };
        let Answer { reading, rows } = read(&host(false, asked.clone())).unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "host_info",
                "list_threads",
                "workspace_view",
                "list_automations"
            ]
        );
        assert_eq!(
            reading.counts,
            Counts {
                working: 1,
                need_you: 2,
                automations: Some(0),
            }
        );
        assert_eq!(reading.host_version, None);
        // What it lists is kept for the sidebar.
        assert_eq!(rows.host.as_ref().map(|host| host.id.as_str()), Some("h"));
        assert_eq!(rows.projects.len(), 1);
        assert_eq!(rows.projects[0].path, PathBuf::from("/repo"));
        assert_eq!(
            rows.worktrees[&PathBuf::from("/trees/fix")].main,
            PathBuf::from("/repo")
        );
        assert_eq!(rows.threads.len(), 3);
        assert_eq!(rows.unread, BTreeSet::from(["c".to_owned()]));

        // A host with no workspace and no automations: its threads still
        // count and are listed, under no host identity.
        let Answer { reading, rows } = read(&host(true, Arc::default())).unwrap();
        assert_eq!(rows.host, None);
        assert!(rows.projects.is_empty());
        assert_eq!(rows.threads.len(), 3);
        assert_eq!(
            reading.counts,
            Counts {
                working: 1,
                need_you: 1,
                automations: None,
            }
        );
    }

    #[test]
    fn a_confirmed_remote_pin_survives_a_stale_poll() {
        let machine = id("build");
        let transport = tailnet(7744);
        let mut links = MachineLinks::default();
        let epoch = links.sync([(&machine, &transport)])[0].2;
        let mut rows = rows(Some("host"), "/repo", &[("thread", 1)]);
        links.record(&machine, epoch, Ok(listing(rows.clone())));
        assert!(links.pin_target(&machine, "thread").is_none());
        rows.thread_pins = true;
        links.record(&machine, epoch, Ok(listing(rows.clone())));
        assert_eq!(
            links.pin_target(&machine, "thread"),
            Some((epoch, transport.clone(), true))
        );
        let snapshot = host::Snapshot {
            id: "thread".into(),
            checkout: "/repo".into(),
            pinned: true,
            pinned_at: Some(3),
            ..Default::default()
        };
        let next = links.confirm_pin(&machine, epoch, &snapshot).unwrap();
        assert!(links.record(&machine, epoch, Ok(listing(rows))).is_none());
        assert_eq!(
            links.pin_target(&machine, "thread"),
            Some((next, transport, false))
        );
    }

    #[test]
    fn a_machine_that_stops_answering_keeps_its_last_rows() {
        let build = id("build");
        let there = tailnet(7744);
        let mut links = MachineLinks::default();
        let epoch = links.sync([(&build, &there)])[0].2;
        // Nothing is listed until the link first answers.
        assert_eq!(links.rows(&build), None);
        assert!(links.listed(&build, "Build").is_none());

        let listed = rows(Some("h-build"), "/srv/app", &[("t1", 5)]);
        links.record(&build, epoch, Ok(listing(listed.clone())));
        assert_eq!(links.rows(&build), Some(&listed));
        assert!(links.listed(&build, "Build").unwrap().online);

        // It stops answering: the rows stay, and say it is not reachable.
        links.record(&build, epoch, Err("No answer.".into()));
        assert_eq!(links.rows(&build), Some(&listed));
        let kept = links.listed(&build, "Build").unwrap();
        assert!(!kept.online);
        assert_eq!(kept.rows.threads.len(), 1);

        // Only a change to what is listed moves the revision.
        let seen = links.revision();
        links.record(&build, epoch, Err("No answer.".into()));
        assert_eq!(links.revision(), seen);

        // It answers again with less: what it lists now replaces the rest.
        let fewer = rows(Some("h-build"), "/srv/app", &[]);
        links.record(&build, epoch, Ok(listing(fewer.clone())));
        assert_eq!(links.rows(&build), Some(&fewer));
        assert!(links.listed(&build, "Build").unwrap().online);
        assert!(links.revision() > seen);
        let seen = links.revision();
        links.record(&build, epoch, Ok(listing(fewer.clone())));
        assert_eq!(links.revision(), seen, "the same answer changes nothing");
        links.sync([]);
        assert!(links.revision() > seen, "its rows went with the link");
    }

    #[test]
    fn a_link_that_ends_takes_its_rows_with_it() {
        let (studio, build) = (id("studio"), id("build"));
        let (local, there) = (Transport::Local, tailnet(7744));
        let mut links = MachineLinks::default();
        let started = links.sync([(&studio, &local), (&build, &there)]);
        for (machine, _, epoch) in &started {
            let listed = rows(Some(machine.as_str()), "/srv/app", &[("t", 1)]);
            links.record(machine, *epoch, Ok(listing(listed)));
        }
        assert!(links.rows(&build).is_some());

        // The machine is removed, or the window moved to it.
        links.sync([(&studio, &local)]);
        assert_eq!(links.rows(&build), None);
        assert!(links.listed(&build, "Build").is_none());
        assert!(links.rows(&studio).is_some());

        // An edited connection is a new link: its rows wait for its answer,
        // and a late answer from the old link lists nothing.
        let old = started.iter().find(|link| link.0 == studio).unwrap().2;
        let moved = tailnet(7745);
        links.sync([(&studio, &moved)]);
        assert_eq!(links.rows(&studio), None);
        let late = rows(Some("studio"), "/srv/app", &[("t", 1)]);
        assert_eq!(links.record(&studio, old, Ok(listing(late))), None);
        assert_eq!(links.rows(&studio), None);
    }

    #[test]
    fn two_entries_to_one_host_are_one_machine() {
        use crate::projects::{ProjectLinks, group};
        let (laptop, studio, direct, old) = (id("laptop"), id("studio"), id("direct"), id("old"));
        // The window's machine, read from its own connection.
        let here = rows(Some("h-laptop"), "/home/dev/app", &[("mine", 9)]);
        // One host saved twice, over SSH and over Tailscale, and a host too
        // old to say who it is.
        let over_ssh = rows(Some("h-studio"), "/srv/app", &[("theirs", 7)]);
        let directly = rows(Some("h-studio"), "/srv/app", &[("theirs", 7)]);
        let mut unnamed = rows(None, "/srv/legacy", &[("older", 3)]);
        unnamed.projects.clear();
        let listed = |machine, name, online, rows| Listed {
            machine,
            name,
            online,
            rows,
        };
        let machines = hosts([
            listed(&laptop, "Laptop", true, &here),
            listed(&studio, "Studio", true, &over_ssh),
            listed(&direct, "Studio direct", false, &directly),
            listed(&old, "Old", true, &unnamed),
        ]);
        assert_eq!(
            machines
                .iter()
                .map(|(machine, host)| (machine.as_str(), host.host.0.as_str(), host.online))
                .collect::<Vec<_>>(),
            [
                ("laptop", "h-laptop", true),
                ("studio", "h-studio", true),
                ("old", "machine:old", true),
            ]
        );

        // The copies of one repository are one project, under the names the
        // person gave the machines, with each machine's thread listed once.
        let hosts: Vec<_> = machines.into_iter().map(|(_, host)| host).collect();
        let groups = group(&hosts, &ProjectLinks::default(), None);
        assert_eq!(groups.len(), 2);
        let app = groups.iter().find(|group| group.name == "app").unwrap();
        assert_eq!(
            app.copies
                .iter()
                .map(|copy| copy.host_name.as_str())
                .collect::<Vec<_>>(),
            ["Laptop", "Studio"]
        );
        assert_eq!(
            app.threads
                .iter()
                .map(|(host, thread)| (host.0.as_str(), thread.id.as_str()))
                .collect::<Vec<_>>(),
            [("h-laptop", "mine"), ("h-studio", "theirs")]
        );
        let legacy = groups.iter().find(|group| group.name == "legacy").unwrap();
        assert_eq!(legacy.copies[0].host_name, "Old");
        assert_eq!(legacy.threads.len(), 1);

        // Listing one machine keeps its copy and its threads alone.
        let only = group(&hosts, &ProjectLinks::default(), Some(&hosts[1].host));
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].threads.len(), 1);
        assert_eq!(only[0].threads[0].1.id, "theirs");
    }

    fn line(report: &Report, this_window: bool) -> String {
        row_line(&row_words(report, this_window))
    }

    #[test]
    fn a_row_says_what_the_host_reports() {
        let busy = Report::Reachable(reading(2, 1, Some(3)));
        assert_eq!(
            line(&busy, false),
            "2 working · 1 needs you · 3 automations"
        );
        assert_eq!(
            line(&busy, true),
            "This window · 2 working · 1 needs you · 3 automations"
        );
        let words = row_words(&busy, false);
        assert_eq!(
            words.iter().map(|word| word.needs_you).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(
            line(&Report::Reachable(reading(0, 4, Some(1))), false),
            "4 need you · 1 automation"
        );
        // Nothing to count, and a host with no automations to ask about.
        assert_eq!(line(&Report::Reachable(reading(0, 0, None)), false), "Idle");
        assert_eq!(
            line(&Report::Reachable(reading(0, 0, Some(0))), true),
            "This window · Idle"
        );
        assert_eq!(line(&Report::Checking, false), "Checking…");
        assert_eq!(
            line(&Report::Unreachable("ssh: no route".into()), false),
            "Not reachable"
        );
        assert_eq!(
            line(
                &Report::Unreachable("The host is not connected.".into()),
                true
            ),
            "This window · Offline"
        );
    }

    #[test]
    fn typing_filters_by_name_or_address() {
        let machines = [
            ("This Mac", "Local"),
            ("Studio", "SSH dev@studio"),
            ("Build host", "Tailnet builder:7744"),
        ];
        let kept = |typed: &str| filter(machines, typed);
        assert_eq!(kept(""), [0, 1, 2]);
        assert_eq!(kept("  "), [0, 1, 2]);
        assert_eq!(kept("stu"), [1]);
        assert_eq!(kept("BUILD"), [2]);
        assert_eq!(kept("dev@"), [1]);
        assert_eq!(kept("host tail"), [2]);
        assert_eq!(kept("mac studio"), Vec::<usize>::new());
        assert_eq!(kept("nothing"), Vec::<usize>::new());
    }
}
