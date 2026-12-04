//! GPUI-free automations view models, formatting, and state transitions.

use std::{
    collections::{BTreeSet, HashMap},
    time::Duration,
};

use crate::{
    automation_form::ZoneRules,
    host::{
        self, RecordKind, ThreadSummary, TurnOutcome, TurnRecord,
        automations::{
            Definition, DetailReply, LastResult, Occurrence, OccurrenceOutcome, Schedule, State,
            Summary,
        },
    },
    navigation::{self, ThreadRowState},
    next_runs::run_time_words,
};

/// How many receipts the Runs list draws. The host keeps them all.
pub const RUNS_SHOWN: usize = 50;

/// When each of an automation's newest receipts was due, on the wall clock
/// of the automation's time zone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunTimes {
    zone: String,
    words: HashMap<u64, String>,
}

impl RunTimes {
    /// Reads the zone's rules from disk: call on a background executor,
    /// never in render. A zone this machine cannot read words nothing.
    pub fn read(detail: &DetailReply) -> Self {
        let zone = detail.automation.definition.schedule.time_zone().trim();
        let Some(rules) = ZoneRules::read(zone) else {
            return Self::default();
        };
        let words = newest(&detail.occurrences)
            .into_iter()
            .take(RUNS_SHOWN)
            .filter_map(|receipt| {
                let secs = i64::try_from(receipt.due / 1000).ok()?;
                Some((receipt.due, run_time_words(rules.wall_clock(secs)?)))
            })
            .collect();
        Self {
            zone: zone.to_owned(),
            words,
        }
    }

    /// Words made for another time zone are not this schedule's.
    fn get(&self, schedule: &Schedule, due: u64) -> Option<&str> {
        (self.zone == schedule.time_zone().trim())
            .then(|| self.words.get(&due))
            .flatten()
            .map(String::as_str)
    }
}

fn newest(occurrences: &[Occurrence]) -> Vec<&Occurrence> {
    let mut newest: Vec<_> = occurrences.iter().collect();
    newest.sort_by_key(|receipt| std::cmp::Reverse(receipt.due));
    newest
}

/// A `get_automation` reply, with its receipts' due times when they were worded.
pub struct Detail {
    pub reply: DetailReply,
    times: Option<RunTimes>,
}

impl From<DetailReply> for Detail {
    fn from(reply: DetailReply) -> Self {
        Self { reply, times: None }
    }
}

impl Detail {
    /// Words the reply's due times. It reads the zone's rules from disk:
    /// background executor only.
    pub fn worded(reply: DetailReply) -> Self {
        let times = Some(RunTimes::read(&reply));
        Self { reply, times }
    }
}

/// Reads an automation and words its receipts' due times. It waits on the
/// host and reads the zone's rules from disk: background executor only.
pub fn read_detail(client: &host::Client, id: &str) -> Result<Detail, host::Error> {
    host::automations::get(client, id).map(Detail::worded)
}

/// The ID of the message a run sent, from its receipt's request ID. The host
/// submits a run under that ID, as it does a typed message.
pub fn run_message_id(request_id: &str) -> String {
    format!("request-{request_id}")
}

/// One row of an automation's Runs list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunRow {
    pub request_id: String,
    /// When it was due: wall-clock words in the automation's time zone, or
    /// its age when the zone's rules were not read.
    pub when: String,
    pub outcome: OccurrenceOutcome,
    /// What happened, with the host's reason: `Started`, `Skipped: Checkout is busy.`
    pub what: String,
    /// How the run's turn ended, when the host recorded it and the record is loaded.
    pub ended: Option<TurnOutcome>,
}

/// An automation's receipts, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Runs {
    pub rows: Vec<RunRow>,
    pub total: usize,
    /// Receipts older than the rows.
    pub earlier: usize,
    pub skipped: usize,
    pub missed: usize,
}

impl Runs {
    /// What the closed list says: how many runs did not start.
    pub fn note(&self) -> Option<String> {
        let parts: Vec<_> = [(self.skipped, "skipped"), (self.missed, "missed")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, word)| format!("{count} {word}"))
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// `records` are the automation thread's loaded turn records. A run whose
/// record is not among them says only what its receipt says.
pub fn runs(item: &AutomationItem, records: &[TurnRecord], now_ms: u64) -> Runs {
    let count = |outcome| {
        item.occurrences
            .iter()
            .filter(|receipt| receipt.outcome == outcome)
            .count()
    };
    let rows = newest(&item.occurrences)
        .into_iter()
        .take(RUNS_SHOWN)
        .map(|receipt| RunRow {
            request_id: receipt.request_id.clone(),
            when: item
                .run_times
                .get(&item.summary.schedule, receipt.due)
                .map_or_else(|| ago(receipt.due, now_ms), str::to_owned),
            outcome: receipt.outcome,
            what: run_words(receipt.outcome, receipt.detail.as_deref()),
            ended: (receipt.outcome == OccurrenceOutcome::Queued)
                .then(|| turn_end(records, &receipt.request_id))
                .flatten(),
        })
        .collect();
    Runs {
        rows,
        total: item.occurrences.len(),
        earlier: item.occurrences.len().saturating_sub(RUNS_SHOWN),
        skipped: count(OccurrenceOutcome::Skipped),
        missed: count(OccurrenceOutcome::Missed),
    }
}

fn turn_end(records: &[TurnRecord], request_id: &str) -> Option<TurnOutcome> {
    records
        .iter()
        .find(|record| {
            record.kind == RecordKind::Turn && record.request_ids.iter().any(|id| id == request_id)
        })
        .and_then(|record| record.outcome)
}

pub fn ended_word(outcome: TurnOutcome) -> &'static str {
    match outcome {
        TurnOutcome::Finished => "Finished",
        TurnOutcome::Failed => "Failed",
        TurnOutcome::Stopped => "Stopped",
        TurnOutcome::Interrupted => "Interrupted",
    }
}

fn run_words(outcome: OccurrenceOutcome, detail: Option<&str>) -> String {
    if outcome == OccurrenceOutcome::Pending {
        return "Starting…".into();
    }
    let label = outcome_label(outcome);
    match detail.map(str::trim).filter(|text| !text.is_empty()) {
        Some(detail) => format!("{label}: {detail}"),
        None => label.to_owned(),
    }
}

fn ago(time: u64, now_ms: u64) -> String {
    match navigation::age(Some(time), now_ms).as_str() {
        "now" => "just now".to_owned(),
        age => format!("{age} ago"),
    }
}

/// Combined sidebar and header view model for one host automation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutomationItem {
    pub summary: Summary,
    needs_deadline: bool,
    pub thread_id: Option<String>,
    pub pause_reason: Option<String>,
    pub error: Option<String>,
    pub definition: Option<Definition>,
    pub occurrences: Vec<Occurrence>,
    pub run_times: RunTimes,
}

impl AutomationItem {
    pub fn from_summary(summary: Summary) -> Self {
        let thread_id = summary.thread_id.clone();
        let pause_reason = summary.pause_reason.clone();
        let error = summary.error.clone();
        Self {
            summary,
            needs_deadline: false,
            thread_id,
            pause_reason,
            error,
            definition: None,
            occurrences: Vec::new(),
            run_times: RunTimes::default(),
        }
    }

    /// Merges a `get_automation` reply into this item.
    pub fn apply_detail(&mut self, detail: impl Into<Detail>) {
        let Detail {
            reply: detail,
            times,
        } = detail.into();
        // A reply without worded times keeps the ones it has: they are
        // keyed by due time and zone, so they cannot mislabel a receipt.
        if let Some(times) = times {
            self.run_times = times;
        }
        let record = detail.automation;
        self.summary.name = record.definition.name.clone();
        self.summary.schedule = record.definition.schedule.clone();
        self.summary.target_path = record.definition.target.path().to_path_buf();
        self.needs_deadline = self.summary.state != State::Active
            && record.state == State::Active
            && self.summary.next_run.is_none();
        self.summary.state = record.state;
        if record.state != State::Active {
            self.summary.next_run = None;
        }
        if let Some(latest) = detail.occurrences.first() {
            self.summary.last_result = Some(LastResult {
                due: latest.due,
                outcome: latest.outcome,
                detail: latest.detail.clone(),
            });
        }
        self.thread_id = record.thread_id.or(self.thread_id.take());
        self.pause_reason = record.pause_reason;
        self.error = record.error;
        self.definition = Some(record.definition);
        self.occurrences = detail.occurrences;
    }

    /// Merges a refreshed `Summary` (from `list_automations`, `pause_automation`,
    /// or `resume_automation`) while retaining previously loaded detail fields.
    pub fn apply_summary(&mut self, summary: Summary) {
        if let Some(thread_id) = summary.thread_id.clone() {
            self.thread_id = Some(thread_id);
        }
        if summary.state == State::Active {
            self.pause_reason = None;
            self.error = None;
        } else if let Some(reason) = summary.pause_reason.clone() {
            self.pause_reason = Some(reason);
        }
        if let Some(error) = summary.error.clone() {
            self.error = Some(error);
        }
        self.summary = summary;
    }

    fn has_receipt(&self, due: u64) -> bool {
        let decided = |time, outcome| time == due && outcome != OccurrenceOutcome::Pending;
        self.summary
            .last_result
            .as_ref()
            .is_some_and(|r| decided(r.due, r.outcome))
            || self.occurrences.iter().any(|r| decided(r.due, r.outcome))
    }

    pub fn effective_thread_id(&self) -> Option<&str> {
        self.thread_id
            .as_deref()
            .or(self.summary.thread_id.as_deref())
    }

    /// Reason why a paused automation stopped running, if the host reported one.
    pub fn effective_pause_reason(&self) -> Option<&str> {
        if self.summary.state != State::Paused {
            return None;
        }
        self.pause_reason
            .as_deref()
            .or(self.summary.pause_reason.as_deref())
            .or_else(|| {
                self.summary
                    .last_result
                    .as_ref()
                    .filter(|last| last.outcome == OccurrenceOutcome::Paused)
                    .and_then(|last| last.detail.as_deref())
            })
            .map(str::trim)
            .filter(|reason| !reason.is_empty())
    }

    /// Placement error for a failed automation, if reported.
    pub fn effective_error(&self) -> Option<&str> {
        if self.summary.state != State::Failed {
            return None;
        }
        self.error
            .as_deref()
            .or(self.summary.error.as_deref())
            .map(str::trim)
            .filter(|message| !message.is_empty())
    }

    pub fn supported(&self) -> bool {
        self.summary.state != State::Unsupported && self.summary.schedule != Schedule::Unsupported
    }
}

/// Window-owned state for the selected host's automations.
#[derive(Default)]
pub struct AutomationsState {
    /// True only once the current host answered `list_automations` without `invalid_request`.
    pub supported: bool,
    pub items: Vec<AutomationItem>,
    pub revision: u64,
    pub collapsed: bool,
    pub loading: bool,
    pub refresh_queued: bool,
    preparing_polls: u32,
    // Last advertised deadline and retry exponent for each active card.
    deadlines: HashMap<String, (u64, u32)>,
    // Keep stamps for deleted IDs so outstanding reads cannot restore them.
    card_revisions: HashMap<String, u64>,
    refresh_revision: u64,
    pub busy: Option<String>,
    pub confirm_delete: Option<String>,
    /// The automation whose Runs list is open. Closed at first.
    pub runs_open: Option<String>,
    /// Inline status or error note for one automation: `(id, message, is_error)`.
    pub note: Option<(String, String, bool)>,
    pub error: Option<String>,
    pub generation: u64,
    pub action_generation: u64,
    pub epoch: u64,
    /// Thread ID to open once the thread list catches up with a newly placed automation.
    pub pending_open_thread: Option<String>,
    /// The automation created with a first run asked for, until that run is
    /// requested or given up. Never saved: it ends with the connection.
    pub first_run: Option<String>,
}

/// What to do about the run asked for when an automation was created.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstRun {
    /// Still being set up, or another action is in flight.
    Wait,
    /// Set up: ask for the run now.
    Start,
    /// It cannot run as it stands, or the wish is gone.
    GiveUp,
}

impl AutomationsState {
    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Whether the sidebar shows an Automations section. It appears once
    /// there is one automation to list, or a failure to explain; creating the
    /// first goes through the palette. Hidden while the first list loads, so
    /// nothing flashes in and out.
    pub fn section_visible(&self) -> bool {
        self.supported && (!self.items.is_empty() || self.error.is_some())
    }

    pub fn reset_for_machine(&mut self) {
        self.reset_for_reconnect(self.epoch);
    }

    pub fn reset_for_reconnect(&mut self, epoch: u64) {
        self.epoch = epoch;
        self.supported = false;
        self.items.clear();
        self.deadlines.clear();
        self.card_revisions.clear();
        self.refresh_queued = false;
        self.preparing_polls = 0;
        self.loading = false;
        self.busy = None;
        self.confirm_delete = None;
        self.runs_open = None;
        self.note = None;
        self.error = None;
        self.pending_open_thread = None;
        self.first_run = None;
        self.generation = self.generation.wrapping_add(1);
        self.action_generation = self.action_generation.wrapping_add(1);
        self.bump();
    }

    pub fn begin_refresh(&mut self, epoch: u64) -> Option<u64> {
        if self.loading {
            self.refresh_queued = true;
            return None;
        }
        self.refresh_queued = false;
        self.epoch = epoch;
        self.generation = self.generation.wrapping_add(1);
        self.refresh_revision = self.revision;
        self.loading = true;
        // A failure stays until the retry answers, so its section holds still.
        Some(self.generation)
    }

    pub fn next_preparing_delay(&mut self) -> Option<std::time::Duration> {
        if !self.has_preparing() {
            self.preparing_polls = 0;
            return None;
        }
        if self.preparing_polls >= 6 {
            return None;
        }
        let seconds = 1 << self.preparing_polls;
        self.preparing_polls += 1;
        Some(std::time::Duration::from_secs(seconds))
    }

    pub fn card_revision(&self, id: &str) -> u64 {
        self.card_revisions.get(id).copied().unwrap_or_default()
    }

    pub fn record_successful_action(&mut self, id: &str) {
        self.bump();
        self.card_revisions.insert(id.to_owned(), self.revision);
    }

    pub fn next_refresh_delay(&mut self, now_ms: u64) -> Option<Duration> {
        let previous = std::mem::take(&mut self.deadlines);
        let scheduled = self
            .items
            .iter()
            .filter(|item| item.supported() && item.summary.state == State::Active)
            .filter_map(|item| {
                let summary = &item.summary;
                // A claim can advance the schedule before the host records its decision.
                let pending = previous.get(&summary.id).copied().filter(|(due, _)| {
                    (*due <= now_ms || summary.next_run.is_none()) && !item.has_receipt(*due)
                });
                let (due, attempt) = pending.or_else(|| summary.next_run.map(|due| (due, 0)))?;
                let (delay, next_attempt) = if due > now_ms {
                    (Duration::from_millis((due - now_ms).max(1000)), 0)
                } else {
                    (Duration::from_secs(1 << attempt), (attempt + 1).min(5))
                };
                self.deadlines
                    .insert(summary.id.clone(), (due, next_attempt));
                Some(delay)
            })
            .min();
        scheduled
            .into_iter()
            .chain(self.next_preparing_delay())
            .min()
    }

    /// Installs a background refresh result if its epoch and generation still match.
    pub fn apply_list(
        &mut self,
        epoch: u64,
        generation: u64,
        result: Result<Option<Vec<AutomationItem>>, String>,
    ) -> bool {
        if self.epoch != epoch || self.generation != generation {
            return false;
        }
        self.loading = false;
        match result {
            Ok(Some(items)) => {
                self.supported = true;
                let mut merged = Vec::with_capacity(items.len());
                for item in items {
                    if self.card_revision(&item.summary.id) <= self.refresh_revision {
                        self.refresh_queued |= item.needs_deadline;
                        merged.push(item);
                    } else if let Some(current) = self.by_id(&item.summary.id) {
                        merged.push(current.clone());
                    }
                }
                for current in &self.items {
                    if self.card_revision(&current.summary.id) > self.refresh_revision
                        && !merged
                            .iter()
                            .any(|item| item.summary.id == current.summary.id)
                    {
                        merged.push(current.clone());
                    }
                }
                self.items = merged;
                self.error = None;
                if let Some(confirm) = &self.confirm_delete
                    && !self.items.iter().any(|item| item.summary.id == *confirm)
                {
                    self.confirm_delete = None;
                }
            }
            Ok(None) => {
                self.items.retain(|item| {
                    self.card_revisions
                        .get(&item.summary.id)
                        .is_some_and(|revision| *revision > self.refresh_revision)
                });
                self.supported = !self.items.is_empty();
                self.confirm_delete = None;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(error);
            }
        }
        self.bump();
        true
    }

    /// Whether the first run asked for `id` at creation can be requested yet.
    /// A run needs the automation set up, and one action goes at a time.
    pub fn first_run_step(&self, id: &str) -> FirstRun {
        if self.first_run.as_deref() != Some(id) {
            return FirstRun::GiveUp;
        }
        match self.by_id(id).filter(|item| item.supported()) {
            Some(item) => match item.summary.state {
                State::Preparing => FirstRun::Wait,
                State::Active if self.busy.is_some() => FirstRun::Wait,
                State::Active => FirstRun::Start,
                _ => FirstRun::GiveUp,
            },
            None => FirstRun::GiveUp,
        }
    }

    pub fn begin_action(&mut self, epoch: u64, id: String) -> Option<u64> {
        if self.busy.is_some() || !self.by_id(&id).is_some_and(AutomationItem::supported) {
            return None;
        }
        self.epoch = epoch;
        self.action_generation = self.action_generation.wrapping_add(1);
        self.busy = Some(id);
        Some(self.action_generation)
    }

    pub fn finish_action(&mut self, epoch: u64, generation: u64) -> bool {
        if self.epoch != epoch || self.action_generation != generation {
            return false;
        }
        self.busy = None;
        true
    }

    pub fn apply_summary(&mut self, epoch: u64, summary: Summary) -> bool {
        if self.epoch != epoch {
            return false;
        }
        if let Some(existing) = self
            .items
            .iter_mut()
            .find(|item| item.summary.id == summary.id)
        {
            existing.apply_summary(summary);
        } else {
            self.items.push(AutomationItem::from_summary(summary));
        }
        self.bump();
        true
    }

    pub fn apply_detail(&mut self, epoch: u64, detail: impl Into<Detail>) -> bool {
        if self.epoch != epoch {
            return false;
        }
        let detail = detail.into();
        let id = detail.reply.automation.id.clone();
        if let Some(existing) = self.items.iter_mut().find(|item| item.summary.id == id) {
            existing.apply_detail(detail);
            self.refresh_queued |= existing.needs_deadline;
            self.bump();
            return true;
        }
        false
    }

    pub fn apply_deleted(&mut self, epoch: u64, id: &str) -> bool {
        if self.epoch != epoch {
            return false;
        }
        let before = self.items.len();
        self.items.retain(|item| item.summary.id != id);
        if self.confirm_delete.as_deref() == Some(id) {
            self.confirm_delete = None;
        }
        if self.runs_open.as_deref() == Some(id) {
            self.runs_open = None;
        }
        if self
            .note
            .as_ref()
            .is_some_and(|(note_id, _, _)| note_id == id)
        {
            self.note = None;
        }
        if self.items.len() != before {
            self.bump();
        }
        true
    }

    pub fn set_confirm_delete(&mut self, id: Option<String>) {
        if self.confirm_delete != id {
            self.confirm_delete = id;
            self.bump();
        }
    }

    pub fn toggle_runs(&mut self, id: &str) {
        self.runs_open = (self.runs_open.as_deref() != Some(id)).then(|| id.to_owned());
        self.bump();
    }

    pub fn set_note(&mut self, id: String, message: String, is_error: bool) {
        self.note = Some((id, message, is_error));
        self.bump();
    }

    pub fn clear_note(&mut self, id: &str) {
        if self
            .note
            .as_ref()
            .is_some_and(|(note_id, _, _)| note_id == id)
        {
            self.note = None;
            self.bump();
        }
    }

    pub fn by_id(&self, id: &str) -> Option<&AutomationItem> {
        self.items.iter().find(|item| item.summary.id == id)
    }

    pub fn by_thread(&self, thread_id: &str) -> Option<&AutomationItem> {
        self.items
            .iter()
            .find(|item| item.effective_thread_id() == Some(thread_id))
    }

    pub fn has_preparing(&self) -> bool {
        self.items
            .iter()
            .any(|item| item.supported() && item.summary.state == State::Preparing)
    }

    /// Injects state for headless UI scene tests. Never call from production code.
    pub fn set_for_test(&mut self, supported: bool, items: Vec<AutomationItem>) {
        self.supported = supported;
        self.items = items;
        self.loading = false;
        self.error = None;
        self.bump();
    }
}

/// The mark at the left of an automation's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardMark {
    /// Its thread's state, drawn as a thread card draws it: an automation's
    /// runs are turns of one thread.
    Thread(ThreadRowState),
    Preparing,
    SetupFailed,
    Unsupported,
}

/// The first line of an automation's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardFace {
    pub mark: CardMark,
    /// Drawn at the right, only when there is something to act on or wait for.
    pub word: Option<&'static str>,
    /// The state in words for the accessible name.
    pub spoken: &'static str,
    /// Whether the name is drawn in emphasis text.
    pub emphasis: bool,
}

/// `thread` is the automation's thread when the thread list holds it. A
/// thread the list has not read yet is drawn as one with nothing new.
pub fn card_face(
    item: &AutomationItem,
    thread: Option<&ThreadSummary>,
    unread: &BTreeSet<String>,
) -> CardFace {
    let fixed = |mark, word: &'static str, emphasis| CardFace {
        mark,
        word: Some(word),
        spoken: word,
        emphasis,
    };
    if !item.supported() {
        return fixed(CardMark::Unsupported, "Unsupported", false);
    }
    match item.summary.state {
        State::Unsupported => fixed(CardMark::Unsupported, "Unsupported", false),
        State::Preparing => fixed(CardMark::Preparing, "Preparing", true),
        State::Failed => fixed(CardMark::SetupFailed, "Failed", true),
        State::Active | State::Paused => {
            let state = thread.map_or(ThreadRowState::Other, |thread| {
                navigation::card_state(thread, unread)
            });
            CardFace {
                mark: CardMark::Thread(state),
                word: state.card_word(),
                spoken: thread.map_or("No runs yet", |thread| state.spoken(thread)),
                emphasis: !matches!(state, ThreadRowState::Queued(_) | ThreadRowState::Other),
            }
        }
    }
}

/// Which of an automation's actions can run now, and the hover text that
/// says what each does or why it cannot. The card menu and the strip at the
/// top of the automation's thread share these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionChecks {
    pub paused: bool,
    /// Run now, Pause and Resume.
    pub can_schedule: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    /// Set-up failed and the saved settings can fill a new form.
    pub can_retry: bool,
    pub run_tip: &'static str,
    pub pause_tip: &'static str,
    pub edit_tip: &'static str,
    pub delete_tip: &'static str,
}

pub fn action_checks(item: &AutomationItem, connected: bool, busy: bool) -> ActionChecks {
    let state = item.summary.state;
    let paused = state == State::Paused;
    let ready = item.supported() && connected && !busy;
    let can_schedule = ready && matches!(state, State::Active | State::Paused);
    let blocked = if !item.supported() {
        Some("This automation requires a newer client.")
    } else if !connected {
        Some("Reconnect to the host to manage this automation.")
    } else if busy {
        Some("Waiting for the previous automation action to finish.")
    } else if state == State::Preparing {
        Some("Automation is still preparing.")
    } else if state == State::Failed {
        Some("Automation placement failed.")
    } else {
        None
    };
    let editable = item
        .definition
        .as_ref()
        .is_some_and(|definition| crate::automation_form::edit_fields(definition).is_some());
    let not_editable = (!editable).then_some(if item.definition.is_some() {
        "This automation's schedule needs a newer Plait to edit."
    } else {
        "Loading this automation's saved settings."
    });
    ActionChecks {
        paused,
        can_schedule,
        can_edit: can_schedule && editable,
        can_delete: ready && state != State::Preparing,
        can_retry: ready && state == State::Failed && editable,
        run_tip: blocked.unwrap_or("Start a run now using this automation's saved instructions."),
        pause_tip: blocked.unwrap_or(if paused {
            "Resume scheduled runs for this automation."
        } else {
            "Pause future scheduled runs. Any turn already running keeps going."
        }),
        edit_tip: blocked
            .or(not_editable)
            .unwrap_or("Change the name, instructions, schedule, model, approvals or permissions."),
        delete_tip: if !item.supported() {
            "This automation requires a newer client."
        } else if !connected {
            "Reconnect to the host to delete this automation."
        } else if busy {
            "Waiting for the previous automation action to finish."
        } else if state == State::Preparing {
            "Wait for preparation to finish before deleting."
        } else {
            "Delete this automation. The thread and its history stay as an ordinary thread."
        },
    }
}

pub fn state_label(state: State) -> &'static str {
    match state {
        State::Active => "Active",
        State::Paused => "Paused",
        State::Preparing => "Preparing",
        State::Failed => "Failed",
        State::Unsupported => "Unsupported",
    }
}

pub fn outcome_label(outcome: OccurrenceOutcome) -> &'static str {
    match outcome {
        OccurrenceOutcome::Pending => "Pending",
        // The host's `queued` means it accepted the run.
        OccurrenceOutcome::Queued => "Started",
        OccurrenceOutcome::Skipped => "Skipped",
        OccurrenceOutcome::Paused => "Paused",
        OccurrenceOutcome::Failed => "Failed",
        OccurrenceOutcome::Missed => "Missed",
        OccurrenceOutcome::Other => "Recorded",
    }
}

fn short_weekday(day: u8) -> Option<&'static str> {
    match day {
        0 => Some("Sun"),
        1 => Some("Mon"),
        2 => Some("Tue"),
        3 => Some("Wed"),
        4 => Some("Thu"),
        5 => Some("Fri"),
        6 => Some("Sat"),
        _ => None,
    }
}

fn plural_weekday(day: u8) -> Option<&'static str> {
    match day {
        0 => Some("Sundays"),
        1 => Some("Mondays"),
        2 => Some("Tuesdays"),
        3 => Some("Wednesdays"),
        4 => Some("Thursdays"),
        5 => Some("Fridays"),
        6 => Some("Saturdays"),
        _ => None,
    }
}

/// Compact human-readable schedule phrase for sidebar cards.
pub fn schedule_words(schedule: &Schedule) -> String {
    match schedule {
        Schedule::Unsupported => "Unsupported".into(),
        Schedule::Once { at, .. } => match at.split_once('T') {
            Some((date, time)) => format!("Once, {date} at {time}"),
            None => format!("Once at {at}"),
        },
        Schedule::Hourly { minute: 0, .. } => "Hourly".into(),
        Schedule::Hourly { minute, .. } => format!("Hourly at :{minute:02}"),
        Schedule::Daily { time, .. } => format!("Daily at {time}"),
        Schedule::Weekdays { time, .. } => format!("Weekdays at {time}"),
        Schedule::Weekly { days, time, .. } => {
            let mut sorted = days.clone();
            sorted.sort_unstable();
            sorted.dedup();
            if sorted.len() == 1
                && let Some(day) = plural_weekday(sorted[0])
            {
                return format!("{day} at {time}");
            }
            let names: Vec<&str> = sorted.into_iter().filter_map(short_weekday).collect();
            if names.is_empty() {
                format!("Weekly at {time}")
            } else {
                format!("{} at {time}", names.join(", "))
            }
        }
    }
}

/// Full schedule phrase including its IANA time zone for headers and hover text.
pub fn schedule_with_zone(schedule: &Schedule) -> String {
    let words = schedule_words(schedule);
    let zone = schedule.time_zone().trim();
    if zone.is_empty() {
        words
    } else {
        format!("{words} ({zone})")
    }
}

/// Relative description of an upcoming run time, matching sidebar age style.
pub fn format_next_run(next_run: Option<u64>, now_ms: u64) -> Option<String> {
    let next = next_run?;
    if next <= now_ms {
        return Some("Due now".into());
    }
    let remaining_ms = next - now_ms;
    let minutes = remaining_ms / 60_000;
    let phrase = match minutes {
        0 => "Next in <1m".into(),
        1..60 => format!("Next in {minutes}m"),
        60..1440 => {
            let hours = minutes / 60;
            let rem = minutes % 60;
            if rem == 0 {
                format!("Next in {hours}h")
            } else {
                format!("Next in {hours}h {rem}m")
            }
        }
        _ => format!("Next in {}d", minutes / 1440),
    };
    Some(phrase)
}

/// The one state line in an open automation's thread header: the next run,
/// or the state when there is none. A running schedule with nothing due shows
/// nothing, and the schedule and last run live on the card.
pub fn header_status(state: State, next_run: Option<u64>, now_ms: u64) -> Option<String> {
    match state {
        State::Active => format_next_run(next_run, now_ms),
        other => Some(state_label(other).into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastResultText {
    /// The card's line, e.g. `Started 6m ago` or `Skipped: Checkout is busy. · 2h ago`.
    pub compact: String,
    /// Full description including host detail when present.
    pub full: String,
    pub outcome: OccurrenceOutcome,
}

/// Formats an automation's latest occurrence receipt without inventing missing detail.
pub fn format_last_result(last: Option<&LastResult>, now_ms: u64) -> Option<LastResultText> {
    let last = last?;
    let label = outcome_label(last.outcome);
    let age = navigation::age(Some(last.due), now_ms);
    let detail = last
        .detail
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let when = (!age.is_empty()).then(|| ago(last.due, now_ms));
    let compact = match (last.outcome, detail, when) {
        // Not decided yet, so it has no time of its own to give.
        (OccurrenceOutcome::Pending, ..) => "Starting…".to_owned(),
        (_, Some(detail), Some(when)) => format!("{label}: {detail} · {when}"),
        (_, Some(detail), None) => format!("{label}: {detail}"),
        (_, None, Some(when)) => format!("{label} {when}"),
        (_, None, None) => label.to_owned(),
    };
    let full = match (detail, age.is_empty()) {
        (Some(detail), false) => format!("{label}: {detail} ({age})"),
        (Some(detail), true) => format!("{label}: {detail}"),
        (None, false) => format!("{label} ({age})"),
        (None, true) => label.to_owned(),
    };
    Some(LastResultText {
        compact,
        full,
        outcome: last.outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_status_is_next_run_or_state() {
        assert_eq!(
            header_status(State::Active, Some(1_000_000 + 3 * 3_600_000), 1_000_000).as_deref(),
            Some("Next in 3h")
        );
        assert_eq!(
            header_status(State::Paused, Some(5_000_000), 0).as_deref(),
            Some("Paused")
        );
        assert_eq!(
            header_status(State::Preparing, None, 0).as_deref(),
            Some("Preparing")
        );
        assert_eq!(header_status(State::Active, None, 0), None);
    }

    #[test]
    fn a_retry_keeps_the_failure_until_it_answers() {
        let mut state = AutomationsState {
            supported: true,
            error: Some("offline".into()),
            ..Default::default()
        };
        let generation = state.begin_refresh(0).expect("starts");
        assert!(state.section_visible());
        assert!(state.apply_list(0, generation, Ok(Some(Vec::new()))));
        assert!(!state.section_visible());
    }

    #[test]
    fn section_shows_only_with_something_to_list() {
        let mut state = AutomationsState::default();
        assert!(!state.section_visible());
        state.supported = true;
        assert!(!state.section_visible(), "empty and quiet");
        state.error = Some("offline".into());
        assert!(state.section_visible(), "a failure stays visible");
        state.error = None;
        state
            .items
            .push(AutomationItem::from_summary(sample_summary(
                "a",
                State::Active,
            )));
        assert!(state.section_visible());
        state.supported = false;
        assert!(!state.section_visible());
    }
    use crate::host::{
        ApprovalMode,
        automations::{Automation, CommandPolicy, Target},
        harness::HarnessId,
    };

    fn sample_summary(id: &str, state: State) -> Summary {
        Summary {
            id: id.into(),
            name: "Daily audit".into(),
            schedule: Schedule::Weekdays {
                time: "09:00".into(),
                time_zone: "America/New_York".into(),
            },
            target_path: "/code/forecast".into(),
            state,
            next_run: (state == State::Active).then_some(1_000_000 + 3 * 3_600_000),
            last_result: None,
            pause_reason: None,
            error: None,
            thread_id: None,
        }
    }

    #[test]
    fn schedule_words_formats_every_kind() {
        assert_eq!(
            schedule_words(&Schedule::Once {
                at: "2026-06-01T09:30".into(),
                time_zone: "UTC".into(),
            }),
            "Once, 2026-06-01 at 09:30"
        );
        assert_eq!(
            schedule_words(&Schedule::Hourly {
                minute: 0,
                time_zone: "UTC".into(),
            }),
            "Hourly"
        );
        assert_eq!(
            schedule_words(&Schedule::Hourly {
                minute: 15,
                time_zone: "UTC".into(),
            }),
            "Hourly at :15"
        );
        assert_eq!(
            schedule_words(&Schedule::Daily {
                time: "08:00".into(),
                time_zone: "UTC".into(),
            }),
            "Daily at 08:00"
        );
        assert_eq!(
            schedule_with_zone(&Schedule::Weekdays {
                time: "09:00".into(),
                time_zone: "America/New_York".into(),
            }),
            "Weekdays at 09:00 (America/New_York)"
        );
        assert_eq!(
            schedule_words(&Schedule::Weekly {
                days: vec![1],
                time: "10:00".into(),
                time_zone: "UTC".into(),
            }),
            "Mondays at 10:00"
        );
        assert_eq!(
            schedule_words(&Schedule::Weekly {
                days: vec![5, 1, 3, 1],
                time: "17:30".into(),
                time_zone: "UTC".into(),
            }),
            "Mon, Wed, Fri at 17:30"
        );
    }

    #[test]
    fn next_run_and_last_result_format_honestly() {
        let now = 10_000_000;
        assert_eq!(format_next_run(None, now), None);
        assert_eq!(format_next_run(Some(now), now).as_deref(), Some("Due now"));
        assert_eq!(
            format_next_run(Some(now + 20_000), now).as_deref(),
            Some("Next in <1m")
        );
        assert_eq!(
            format_next_run(Some(now + 15 * 60_000), now).as_deref(),
            Some("Next in 15m")
        );
        assert_eq!(
            format_next_run(Some(now + 3 * 3_600_000), now).as_deref(),
            Some("Next in 3h")
        );
        assert_eq!(
            format_next_run(Some(now + 3 * 3_600_000 + 20 * 60_000), now).as_deref(),
            Some("Next in 3h 20m")
        );
        assert_eq!(
            format_next_run(Some(now + 2 * 86_400_000), now).as_deref(),
            Some("Next in 2d")
        );

        let skipped = LastResult {
            due: now - 10 * 60_000,
            outcome: OccurrenceOutcome::Skipped,
            detail: Some("Checkout is busy.".into()),
        };
        let formatted = format_last_result(Some(&skipped), now).unwrap();
        assert_eq!(formatted.compact, "Skipped: Checkout is busy. · 10m ago");
        assert_eq!(formatted.full, "Skipped: Checkout is busy. (10m)");

        // The host's `queued` receipt means the run was accepted.
        let line = |outcome, age_ms| {
            let last = LastResult {
                due: now - age_ms,
                outcome,
                detail: None,
            };
            format_last_result(Some(&last), now).unwrap().compact
        };
        assert_eq!(
            line(OccurrenceOutcome::Queued, 6 * 60_000),
            "Started 6m ago"
        );
        assert_eq!(line(OccurrenceOutcome::Queued, 5_000), "Started just now");
        assert_eq!(
            line(OccurrenceOutcome::Missed, 2 * 3_600_000),
            "Missed 2h ago"
        );
        assert_eq!(line(OccurrenceOutcome::Pending, 5_000), "Starting…");
    }

    fn thread(status: crate::host::ThreadStatus) -> ThreadSummary {
        ThreadSummary {
            id: "thr-1".into(),
            checkout: "/code/forecast".into(),
            status,
            created_at: Some(1),
            updated_at: Some(2),
            ..Default::default()
        }
    }

    #[test]
    fn a_card_takes_its_mark_and_word_from_its_thread() {
        use crate::host::ThreadStatus;
        let unread = BTreeSet::from(["thr-1".to_owned()]);
        let none = BTreeSet::new();
        let active = AutomationItem::from_summary(sample_summary("a", State::Active));
        let face = |status, unread: &BTreeSet<String>| {
            let face = card_face(&active, Some(&thread(status)), unread);
            (face.mark, face.word, face.spoken, face.emphasis)
        };
        use ThreadRowState::*;
        assert_eq!(
            face(ThreadStatus::Running, &none),
            (CardMark::Thread(Working), None, "Working", true)
        );
        assert_eq!(
            face(ThreadStatus::AwaitingApproval, &none),
            (
                CardMark::Thread(Approval),
                Some("Approve"),
                "Needs approval",
                true
            )
        );
        assert_eq!(
            face(ThreadStatus::Error, &none),
            (CardMark::Thread(Failed), Some("Failed"), "Failed", true)
        );
        assert_eq!(
            face(ThreadStatus::Idle, &unread),
            (CardMark::Thread(FinishedUnread), Some("Done"), "Done", true)
        );
        assert_eq!(
            face(ThreadStatus::Idle, &none),
            (CardMark::Thread(Other), None, "Done", false)
        );

        // A paused automation keeps its thread's mark; the card says Paused on its second line.
        let paused = AutomationItem::from_summary(sample_summary("a", State::Paused));
        assert_eq!(
            card_face(&paused, Some(&thread(ThreadStatus::Running)), &none).mark,
            CardMark::Thread(Working)
        );
        // A thread the list has not read yet is not given a state it may not have.
        let unknown = card_face(&active, None, &none);
        assert_eq!(unknown.mark, CardMark::Thread(Other));
        assert_eq!((unknown.word, unknown.spoken), (None, "No runs yet"));

        for (state, mark, word) in [
            (State::Preparing, CardMark::Preparing, "Preparing"),
            (State::Failed, CardMark::SetupFailed, "Failed"),
            (State::Unsupported, CardMark::Unsupported, "Unsupported"),
        ] {
            let item = AutomationItem::from_summary(sample_summary("a", state));
            // The thread's state never hides that set-up is unfinished.
            let face = card_face(&item, Some(&thread(ThreadStatus::Running)), &none);
            assert_eq!((face.mark, face.word), (mark, Some(word)));
        }
    }

    fn receipt(id: &str, due: u64, outcome: OccurrenceOutcome, detail: Option<&str>) -> Occurrence {
        Occurrence {
            automation_id: None,
            request_id: id.into(),
            revision: None,
            due,
            outcome,
            detail: detail.map(str::to_owned),
        }
    }

    fn turn_record(request: &str, outcome: Option<TurnOutcome>) -> TurnRecord {
        TurnRecord {
            id: format!("rec-{request}"),
            request_ids: vec![request.into()],
            request_ids_offset: 0,
            request_ids_total: 1,
            kind: RecordKind::Turn,
            undoes: None,
            outcome,
            state: host::RecordState::Ready,
            head_moved: false,
            after_restart: false,
            paths: Vec::new(),
            paths_offset: 0,
            paths_total: 0,
            not_covered: Vec::new(),
            not_covered_offset: 0,
            not_covered_total: 0,
            created_at: 0,
        }
    }

    // 2026-12-02 14:00 UTC, a Wednesday: 09:00 in New York.
    const WEDNESDAY: u64 = 1_796_220_000_000;
    const DAY: u64 = 86_400_000;

    fn detail_with(occurrences: Vec<Occurrence>) -> DetailReply {
        let mut detail = sample_detail(State::Active);
        detail.occurrences = occurrences;
        detail
    }

    #[test]
    fn runs_are_listed_newest_first_with_what_happened_and_how_each_ended() {
        use OccurrenceOutcome::*;
        let detail = detail_with(vec![
            receipt("monday", WEDNESDAY - 2 * DAY, Missed, None),
            receipt("wednesday", WEDNESDAY, Queued, None),
            receipt(
                "tuesday",
                WEDNESDAY - DAY,
                Skipped,
                Some(" Checkout is busy. "),
            ),
            receipt("friday", WEDNESDAY - 5 * DAY, Queued, None),
            receipt("thursday", WEDNESDAY - 6 * DAY, Queued, None),
        ]);
        let mut item = AutomationItem::from_summary(sample_summary("a1", State::Active));
        item.apply_detail(Detail::worded(detail));
        let records = [
            turn_record("wednesday", Some(TurnOutcome::Finished)),
            // A run still going has a record and no ending yet.
            turn_record("friday", None),
            // A skipped run started no turn, whatever a record claims.
            turn_record("tuesday", Some(TurnOutcome::Failed)),
        ];
        let runs = runs(&item, &records, WEDNESDAY + 60_000);
        let rows: Vec<_> = runs
            .rows
            .iter()
            .map(|row| (row.when.as_str(), row.what.as_str(), row.ended))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "Wed, Dec 2 at 09:00",
                    "Started",
                    Some(TurnOutcome::Finished)
                ),
                ("Tue, Dec 1 at 09:00", "Skipped: Checkout is busy.", None),
                ("Mon, Nov 30 at 09:00", "Missed", None),
                ("Fri, Nov 27 at 09:00", "Started", None),
                // No record is loaded for this run, so nothing is said of its end.
                ("Thu, Nov 26 at 09:00", "Started", None),
            ]
        );
        assert_eq!((runs.total, runs.earlier), (5, 0));
        assert_eq!(runs.note().as_deref(), Some("1 skipped · 1 missed"));
        assert_eq!(
            run_message_id(&runs.rows[0].request_id),
            "request-wednesday"
        );
    }

    #[test]
    fn run_times_follow_the_automations_zone_across_daylight_saving() {
        // 09:00 in New York the Friday before and the Monday after the clocks go back.
        let (before, after) = (1_793_365_200_000, 1_793_628_000_000);
        let detail = detail_with(vec![
            receipt("before", before, OccurrenceOutcome::Queued, None),
            receipt("after", after, OccurrenceOutcome::Queued, None),
        ]);
        let times = RunTimes::read(&detail);
        let schedule = &detail.automation.definition.schedule;
        assert_eq!(times.get(schedule, before), Some("Fri, Oct 30 at 09:00"));
        assert_eq!(times.get(schedule, after), Some("Mon, Nov 2 at 09:00"));
        // Times worded for one zone are not shown once the schedule names another.
        let moved = Schedule::Daily {
            time: "09:00".into(),
            time_zone: "Asia/Tokyo".into(),
        };
        assert_eq!(times.get(&moved, before), None);
    }

    #[test]
    fn a_run_falls_back_to_its_age_and_old_runs_are_counted_not_drawn() {
        let now = WEDNESDAY;
        let mut item = AutomationItem::from_summary(sample_summary("a1", State::Active));
        // A reply applied without worded times, as a zone this machine cannot read leaves it.
        item.apply_detail(detail_with(
            (0..RUNS_SHOWN as u64 + 3)
                .map(|hour| {
                    receipt(
                        &format!("r{hour}"),
                        now - hour * 3_600_000,
                        OccurrenceOutcome::Pending,
                        None,
                    )
                })
                .collect(),
        ));
        let runs = runs(&item, &[], now);
        assert_eq!(runs.rows.len(), RUNS_SHOWN);
        assert_eq!((runs.total, runs.earlier), (RUNS_SHOWN + 3, 3));
        assert_eq!(runs.rows[0].when, "just now");
        assert_eq!(runs.rows[2].when, "2h ago");
        assert_eq!(runs.rows[0].what, "Starting…");
        assert_eq!(runs.note(), None);
    }

    #[test]
    fn the_runs_list_is_closed_at_first_and_closes_with_its_automation() {
        let mut state = AutomationsState::default();
        state.apply_summary(0, sample_summary("a1", State::Active));
        assert_eq!(state.runs_open, None);
        state.toggle_runs("a1");
        assert_eq!(state.runs_open.as_deref(), Some("a1"));
        state.toggle_runs("a1");
        assert_eq!(state.runs_open, None);
        state.toggle_runs("a1");
        assert!(state.apply_deleted(0, "a1"));
        assert_eq!(state.runs_open, None);
        state.toggle_runs("a1");
        state.reset_for_machine();
        assert_eq!(state.runs_open, None);
    }

    #[test]
    fn actions_follow_the_automation_and_the_connection() {
        let mut item = AutomationItem::from_summary(sample_summary("a1", State::Active));
        // Edit waits for the saved settings.
        let loading = action_checks(&item, true, false);
        assert!(loading.can_schedule && loading.can_delete && !loading.can_edit);
        assert_eq!(
            loading.edit_tip,
            "Loading this automation's saved settings."
        );

        item.apply_detail(sample_detail(State::Active));
        let ready = action_checks(&item, true, false);
        assert!(ready.can_schedule && ready.can_edit && ready.can_delete && !ready.can_retry);
        assert!(!ready.paused);
        assert!(ready.pause_tip.starts_with("Pause future scheduled runs"));

        for (connected, busy, reason) in [
            (
                false,
                false,
                "Reconnect to the host to manage this automation.",
            ),
            (
                true,
                true,
                "Waiting for the previous automation action to finish.",
            ),
        ] {
            let checks = action_checks(&item, connected, busy);
            assert!(!checks.can_schedule && !checks.can_edit && !checks.can_delete);
            assert_eq!(checks.run_tip, reason);
        }

        item.apply_detail(sample_detail(State::Paused));
        let paused = action_checks(&item, true, false);
        assert!(paused.paused && paused.can_schedule);
        assert_eq!(
            paused.pause_tip,
            "Resume scheduled runs for this automation."
        );

        // A failed set-up can be deleted or tried again, never run.
        item.apply_detail(sample_detail(State::Failed));
        let failed = action_checks(&item, true, false);
        assert!(!failed.can_schedule && !failed.can_edit);
        assert!(failed.can_delete && failed.can_retry);
        assert!(!action_checks(&item, false, false).can_retry);

        item.apply_detail(sample_detail(State::Preparing));
        let preparing = action_checks(&item, true, false);
        assert!(!preparing.can_schedule && !preparing.can_delete && !preparing.can_retry);
        assert_eq!(
            preparing.delete_tip,
            "Wait for preparation to finish before deleting."
        );
    }

    #[test]
    fn refresh_finishing_after_resume_keeps_active_card_and_updates_its_neighbor() {
        let mut state = AutomationsState::default();
        let paused = sample_summary("a", State::Paused);
        state.apply_summary(0, paused.clone());
        let read = state.begin_refresh(0).unwrap();
        let action = state.begin_action(0, "a".into()).unwrap();
        assert!(state.finish_action(0, action));
        state.record_successful_action("a");
        state.apply_summary(0, sample_summary("a", State::Active));
        let neighbor = sample_summary("b", State::Failed);
        state.apply_list(
            0,
            read,
            Ok(Some(vec![
                AutomationItem::from_summary(paused.clone()),
                AutomationItem::from_summary(neighbor.clone()),
            ])),
        );
        assert_eq!(state.by_id("a").unwrap().summary.state, State::Active);
        assert_eq!(state.by_id("b").unwrap().summary, neighbor);

        let fresh = state.begin_refresh(0).unwrap();
        state.apply_list(
            0,
            fresh,
            Ok(Some(vec![AutomationItem::from_summary(paused)])),
        );
        assert_eq!(state.by_id("a").unwrap().summary.state, State::Paused);
    }

    #[test]
    fn refresh_finishing_after_delete_keeps_card_deleted() {
        let mut state = AutomationsState::default();
        let old = sample_summary("a", State::Paused);
        state.apply_summary(0, old.clone());
        let read = state.begin_refresh(0).unwrap();
        let action = state.begin_action(0, "a".into()).unwrap();
        assert!(state.finish_action(0, action));
        state.record_successful_action("a");
        state.apply_deleted(0, "a");
        state.apply_list(0, read, Ok(Some(vec![AutomationItem::from_summary(old)])));
        assert!(state.by_id("a").is_none());
    }

    #[test]
    fn idle_refresh_follows_earliest_active_run_and_retries_overdue_runs() {
        let mut state = AutomationsState::default();
        for (id, due) in [("later", 12_000), ("first", 8_000)] {
            let mut active = sample_summary(id, State::Active);
            active.next_run = Some(due);
            state.apply_summary(0, active);
        }
        assert_eq!(
            state.next_refresh_delay(2_000),
            Some(Duration::from_secs(6))
        );
        assert_eq!(
            state.next_refresh_delay(9_000),
            Some(Duration::from_secs(1))
        );
        state.apply_summary(0, sample_summary("first", State::Paused));
        state.apply_deleted(0, "later");
        assert_eq!(state.next_refresh_delay(9_000), None);
    }

    #[test]
    fn claimed_run_is_watched_until_its_receipt() {
        let mut state = AutomationsState::default();
        let mut summary = sample_summary("once", State::Active);
        summary.next_run = Some(5000);
        state.apply_summary(0, summary.clone());
        assert_eq!(state.next_refresh_delay(0), Some(Duration::from_secs(5)));
        summary.next_run = None;
        state.apply_summary(0, summary.clone());
        for seconds in [1, 2, 4, 8, 16, 32, 32] {
            assert_eq!(
                state.next_refresh_delay(6000),
                Some(Duration::from_secs(seconds))
            );
        }
        summary.last_result = Some(LastResult {
            due: 5000,
            outcome: OccurrenceOutcome::Queued,
            detail: None,
        });
        state.apply_summary(0, summary);
        assert_eq!(state.next_refresh_delay(6000), None);
    }

    #[test]
    fn a_first_run_waits_for_set_up_and_gives_up_on_what_cannot_run() {
        let mut state = AutomationsState::default();
        state.apply_summary(0, sample_summary("a", State::Preparing));
        // No run was asked for at creation.
        assert_eq!(state.first_run_step("a"), FirstRun::GiveUp);

        state.first_run = Some("a".into());
        assert_eq!(state.first_run_step("a"), FirstRun::Wait);
        // The wish is for one automation only.
        assert_eq!(state.first_run_step("b"), FirstRun::GiveUp);

        state.apply_summary(0, sample_summary("a", State::Active));
        assert_eq!(state.first_run_step("a"), FirstRun::Start);
        // One action goes at a time.
        let generation = state.begin_action(0, "a".into()).unwrap();
        assert_eq!(state.first_run_step("a"), FirstRun::Wait);
        assert!(state.finish_action(0, generation));
        assert_eq!(state.first_run_step("a"), FirstRun::Start);

        for stuck in [State::Failed, State::Paused] {
            state.apply_summary(0, sample_summary("a", stuck));
            assert_eq!(state.first_run_step("a"), FirstRun::GiveUp, "{stuck:?}");
        }
        let mut newer = sample_summary("a", State::Active);
        newer.schedule = Schedule::Unsupported;
        state.apply_summary(0, newer);
        assert_eq!(state.first_run_step("a"), FirstRun::GiveUp);

        // A reconnect forgets the wish: the run is never asked for by surprise.
        state.first_run = Some("a".into());
        state.reset_for_reconnect(1);
        assert_eq!(state.first_run, None);
        assert_eq!(state.first_run_step("a"), FirstRun::GiveUp);
    }

    #[test]
    fn preparing_polls_back_off_and_stop() {
        let mut state = AutomationsState::default();
        state.apply_summary(0, sample_summary("a", State::Preparing));
        for seconds in [1, 2, 4, 8, 16, 32] {
            assert_eq!(state.next_preparing_delay().unwrap().as_secs(), seconds);
        }
        assert!(state.next_preparing_delay().is_none());
        let mut summary = sample_summary("a", State::Preparing);
        summary.schedule = Schedule::Unsupported;
        state.apply_summary(0, summary);
        assert!(!state.has_preparing());
        assert!(state.begin_action(0, "a".into()).is_none());
    }

    fn sample_detail(state: State) -> DetailReply {
        DetailReply {
            automation: Automation {
                id: "a1".into(),
                thread_id: Some("thr-1".into()),
                definition: Definition {
                    name: "Daily audit".into(),
                    instructions: "Check dependencies".into(),
                    target: Target::Project {
                        checkout: "/code/forecast".into(),
                    },
                    harness: HarnessId::Pi,
                    provider: "faux".into(),
                    model_id: "faux-1".into(),
                    mode: None,
                    thinking: None,
                    approval: ApprovalMode::Auto,
                    command_policy: CommandPolicy::Sandboxed,
                    schedule: Schedule::Weekdays {
                        time: "09:00".into(),
                        time_zone: "America/New_York".into(),
                    },
                    catch_up_ms: Some(43_200_000),
                },
                revision: Some(2),
                state,
                pause_reason: Some("target missing".into()),
                cursor: 1_000_000,
                missed_count: 0,
                admission_request_id: None,
                error: None,
            },
            occurrences: Vec::new(),
        }
    }

    #[test]
    fn placement_activating_during_list_read_queues_a_deadline_read() {
        let mut placed = AutomationItem::from_summary(sample_summary("a1", State::Preparing));
        placed.apply_detail(sample_detail(State::Active));
        let mut placement = AutomationsState::default();
        let read = placement.begin_refresh(1).unwrap();
        placement.apply_list(1, read, Ok(Some(vec![placed])));
        assert!(placement.refresh_queued);
    }

    #[test]
    fn state_guards_reject_stale_replies_and_preserve_details() {
        let mut state = AutomationsState::default();
        let gen1 = state.begin_refresh(1).unwrap();
        assert_eq!(state.begin_refresh(1), None);
        assert!(state.refresh_queued);
        state.reset_for_reconnect(1);
        let gen2 = state.begin_refresh(1).unwrap();
        assert!(!state.apply_list(1, gen1, Ok(Some(vec![]))));
        assert!(state.loading);

        let item = AutomationItem::from_summary(sample_summary("a1", State::Paused));
        assert!(state.apply_list(1, gen2, Ok(Some(vec![item]))));
        assert!(state.supported);
        assert_eq!(state.items.len(), 1);

        assert!(state.apply_detail(1, sample_detail(State::Paused)));
        assert_eq!(
            state.by_thread("thr-1").unwrap().effective_pause_reason(),
            Some("target missing")
        );

        // Resuming clears pause_reason while preserving thread_id.
        assert!(state.apply_summary(1, sample_summary("a1", State::Active)));
        let resumed = state.by_thread("thr-1").unwrap();
        assert_eq!(resumed.summary.state, State::Active);
        assert_eq!(resumed.effective_pause_reason(), None);

        // Stale epoch replies are ignored.
        assert!(!state.apply_deleted(0, "a1"));
        assert_eq!(state.items.len(), 1);

        state.set_confirm_delete(Some("a1".into()));
        assert!(state.apply_deleted(1, "a1"));
        assert!(state.items.is_empty());
        assert!(state.confirm_delete.is_none());

        // Unsupported host hides the section.
        let gen3 = state.begin_refresh(2).unwrap();
        assert!(state.apply_list(2, gen3, Ok(None)));
        assert!(!state.supported);
    }
}
