//! What Plait knows about each saved machine from the link it keeps to it:
//! whether its host answers, and what that host is doing. The machine menu
//! draws this, so a person sees every machine without switching to it.
//!
//! A link is a background loop owned by the desktop. This module holds what
//! the loop reports and decides when it reads again; it starts nothing.

use crate::{
    host::{self, Client, ThreadSummary},
    machines::{MachineId, Transport},
    navigation::{machine_activity, needs_me_count},
};
use std::{
    collections::{BTreeMap, BTreeSet},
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
    failures: u32,
}

/// The links to the saved machines other than the window's own, keyed by
/// machine. A reply carries the epoch its link was started with, so one from
/// a link that was replaced or dropped changes nothing.
#[derive(Debug, Default)]
pub struct MachineLinks {
    entries: BTreeMap<MachineId, Entry>,
    epochs: u64,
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
                    failures: 0,
                },
            );
            start.push((id.clone(), transport.clone(), self.epochs));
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
        result: Result<Reading, String>,
    ) -> Option<Duration> {
        let entry = self
            .entries
            .get_mut(id)
            .filter(|entry| entry.epoch == epoch)?;
        match result {
            Ok(reading) => {
                entry.failures = 0;
                entry.report = Report::Reachable(reading);
            }
            Err(reason) => {
                entry.failures = entry.failures.saturating_add(1);
                entry.report = Report::Unreachable(reason);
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

    /// Whether anything is watched.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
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

/// Reads one machine's host over `client`: its threads, what is unread, its
/// automations, and its version. Four short requests; call it on a
/// background executor. A host too old to have a workspace or automations
/// answers the rest, and counts nothing for what it lacks.
pub fn read(client: &Client) -> Result<Reading, host::Error> {
    let page: host::ThreadsPage = client.send(&host::Request::list_threads_page(
        None,
        Some(THREADS_READ),
        None,
        false,
    ))?;
    let unread = match host::workspace::view(client) {
        Ok(view) => view
            .seen
            .into_iter()
            .filter(|seen| seen.unread)
            .map(|seen| seen.thread_id)
            .collect(),
        Err(error) if host::workspace::needs_host_update(&error) => BTreeSet::new(),
        Err(error) => return Err(error),
    };
    let automations = host::automations::list(client)?.map(|list| list.len());
    // The version is a detail of the row, never a reason to call it off.
    let host_version = host::release::host_info(client)
        .ok()
        .flatten()
        .and_then(|info| info.release);
    Ok(Reading {
        counts: counts(&page.threads, &unread, automations),
        host_version,
    })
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
        assert_eq!(links.record(&build, old, Ok(reading(4, 0, None))), None);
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
                .record(&build, epoch, Ok(reading(1, 0, None)))
                .is_some()
        );

        // The window moved to `build`, so only `studio` is watched now.
        assert!(links.sync([(&studio, &local)]).is_empty());
        assert_eq!(links.record(&build, epoch, Ok(reading(1, 0, None))), None);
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
            links.record(&build, epoch, Ok(reading(0, 0, Some(0)))),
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
                        json!({"ok": true, "result": {"schema": 1, "host": {"id": "h", "name": "studio", "platform": "linux"}, "revision": 4, "projects": [], "worktrees": [], "seen": [{"thread_id": "c", "updated_at": 2, "state": "idle", "unread": true}]}})
                    }
                    "list_automations" => json!({"ok": true, "result": {"automations": []}}),
                    _ => unknown,
                }
            })
        };
        let reading = read(&host(false, asked.clone())).unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            [
                "list_threads",
                "workspace_view",
                "list_automations",
                "host_info"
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

        // A host with no workspace and no automations: its threads still count.
        let reading = read(&host(true, Arc::default())).unwrap();
        assert_eq!(
            reading.counts,
            Counts {
                working: 1,
                need_you: 1,
                automations: None,
            }
        );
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
