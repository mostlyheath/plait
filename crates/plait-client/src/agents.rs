//! Pure presentation state for agents and background commands a thread starts.
//!
//! No GPUI, no colours, and no sizes live here. Only fields the host reported
//! are presented; states, models, and elapsed times are never inferred.

mod reads;
pub use reads::{AgentDetails, CardRead, CardReads, OpenDetail};

use crate::{
    display_text,
    host::{
        agents::{
            Agent, AgentDoing, AgentKind, AgentState, ThreadAgentReply, ThreadAgents,
            ThreadAgentsReply,
        },
        harness::HarnessId,
    },
};
use std::collections::{HashMap, HashSet};

/// Maximum agent lines drawn under an opened sidebar card before `N more`.
pub const CARD_LINE_LIMIT: usize = 6;

/// Per-thread store of host-reported agents, merged by `id` in received order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentStore {
    /// Counts from the thread list, including agents omitted from individual reads.
    pub summary: Option<ThreadAgents>,
    pub snapshot_truncated: bool,
    /// A newest panel read must catch up with the catalog.
    pub missed_by_watch: bool,
    /// Whether the most recently applied history page omitted agent records.
    pub history_truncated: bool,
    agents: Vec<Agent>,
    index: HashMap<String, usize>,
}

impl AgentStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshots cover a selection of the thread, even when complete.
    pub fn apply(&mut self, incoming: Vec<Agent>, truncated: bool) {
        self.snapshot_truncated = truncated;
        self.missed_by_watch |= truncated;
        self.merge(incoming);
    }

    pub(crate) fn check_summary_counts(&mut self) {
        let Some(summary) = self.summary else {
            return;
        };
        if self.missed_by_watch || (summary.running == 0 && summary.commands == 0) {
            return;
        }
        let mut running = 0;
        let mut commands = 0;
        for agent in self.agents.iter().filter(|a| a.state.is_running()) {
            if agent.counts_as_agent() {
                running += 1;
            } else {
                commands += 1;
            }
        }
        self.missed_by_watch = summary.running > running || summary.commands > commands;
    }

    /// Merge a host-ordered list by ID. Shared IDs anchor it among retained rows.
    pub fn merge(&mut self, incoming: Vec<Agent>) {
        self.merge_through(incoming, self.agents.len());
    }

    /// An older page precedes the retained suffix after its last shared ID.
    pub fn prepend_page(&mut self, incoming: Vec<Agent>) {
        let through_anchor = incoming
            .iter()
            .filter_map(|agent| self.index.get(&agent.id))
            .max()
            .map_or(0, |slot| slot + 1);
        self.merge_through(incoming, through_anchor);
    }

    /// Thread-list pages are contiguous. Replace their rows as a single block
    /// immediately before the newer page, preserving unrelated watch rows.
    pub(super) fn merge_list_page(&mut self, rows: Vec<Agent>, newer: Option<&str>) {
        if rows.is_empty() {
            return;
        }
        let batch = self.batch(rows);
        let boundary = newer
            .and_then(|id| self.index.get(id).copied())
            .or_else(|| {
                batch
                    .agents
                    .iter()
                    .filter_map(|row| self.index.get(&row.id))
                    .max()
                    .map(|i| i + 1)
            })
            .unwrap_or(self.agents.len());
        let mut retained = std::mem::take(&mut self.agents).into_iter();
        self.index.clear();
        for old in retained
            .by_ref()
            .take(boundary)
            .filter(|a| !batch.index.contains_key(&a.id))
        {
            self.push(old);
        }
        for row in batch.agents {
            self.push(row);
        }
        for old in retained.filter(|a| !batch.index.contains_key(&a.id)) {
            self.push(old);
        }
    }

    fn merge_through(&mut self, incoming: Vec<Agent>, retained_count: usize) {
        if incoming.is_empty() {
            return;
        }
        let batch = self.batch(incoming);
        let mut pending = batch.agents.into_iter();
        self.index.clear();
        let mut retained = std::mem::take(&mut self.agents).into_iter();
        for old in retained.by_ref().take(retained_count) {
            if !batch.index.contains_key(&old.id) {
                self.push(old);
            } else if !self.index.contains_key(&old.id) {
                // Emit the incoming list through this shared ID in its own order.
                for next in pending.by_ref() {
                    let at_anchor = next.id == old.id;
                    self.push(next);
                    if at_anchor {
                        break;
                    }
                }
            }
        }
        for next in pending.chain(retained) {
            self.push(next);
        }
    }

    fn batch(&self, incoming: Vec<Agent>) -> Self {
        let mut batch = Self::new();
        for agent in incoming {
            let old = batch.get(&agent.id).or_else(|| self.get(&agent.id));
            let next = match old {
                Some(old)
                    if old.state != agent.state
                        && old.state.is_ended()
                        && !agent.state.has_reported_end() =>
                {
                    old.clone()
                }
                _ => agent,
            };
            if let Some(&slot) = batch.index.get(&next.id) {
                batch.agents[slot] = next;
            } else {
                batch.push(next);
            }
        }
        batch
    }

    fn push(&mut self, agent: Agent) {
        self.index.insert(agent.id.clone(), self.agents.len());
        self.agents.push(agent);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn get(&self, id: &str) -> Option<&Agent> {
        self.index.get(id).and_then(|&slot| self.agents.get(slot))
    }

    pub fn agents(&self) -> &[Agent] {
        &self.agents
    }

    pub fn len(&self) -> usize {
        self.agents.len()
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    /// Group by the first appearance of each turn in the host-ordered list.
    pub fn runs_newest_first(&self) -> impl Iterator<Item = (&str, Vec<&Agent>)> {
        let mut runs = Vec::<(&str, Vec<&Agent>)>::new();
        let mut indices = HashMap::new();
        for agent in &self.agents {
            let run = agent.run.as_str();
            let index = indices.entry(run).or_insert_with(|| {
                runs.push((run, Vec::new()));
                runs.len() - 1
            });
            runs[*index].1.push(agent);
        }
        runs.into_iter().rev()
    }

    pub fn for_run<'a>(&'a self, run: &'a str) -> impl Iterator<Item = &'a Agent> {
        self.agents.iter().filter(move |agent| agent.run == run)
    }

    pub fn placement(&self) -> ConversationPlacement {
        ConversationPlacement::build(&self.agents)
    }
}

/// One agent placed in a conversation slot or list, with its nesting depth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedAgent {
    pub id: String,
    /// `0` at top level; `parent.depth + 1` under a known parent.
    pub depth: usize,
}

/// Where each agent in a thread sits in the conversation.
///
/// - An agent with a `call` takes that call's row.
/// - An agent with a known `parent` sits under its parent.
/// - An agent whose `parent` is unknown sits at top level until the parent arrives.
/// - An agent with no `call` and no known parent sits at the end of its `run`'s work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConversationPlacement {
    by_call: HashMap<String, Vec<PlacedAgent>>,
    at_run_end: HashMap<String, Vec<PlacedAgent>>,
    run_order: Vec<String>,
}

impl ConversationPlacement {
    pub fn build(agents: &[Agent]) -> Self {
        let refs: Vec<&Agent> = agents.iter().collect();
        let (roots, children) = build_forest(&refs);
        let mut placement = Self::default();
        for root in roots {
            let agent = refs[root];
            if let Some(call) = &agent.call {
                let bucket = placement.by_call.entry(call.clone()).or_default();
                collect_subtree(&refs, &children, root, 0, bucket);
            } else {
                let bucket = placement
                    .at_run_end
                    .entry(agent.run.clone())
                    .or_insert_with(|| {
                        placement.run_order.push(agent.run.clone());
                        Vec::new()
                    });
                collect_subtree(&refs, &children, root, 0, bucket);
            }
        }
        placement
    }

    /// Agents that take the place of `call_id`'s tool row, in host received order.
    pub fn for_call(&self, call_id: &str) -> &[PlacedAgent] {
        self.by_call.get(call_id).map_or(&[], Vec::as_slice)
    }

    /// Whether `call_id`'s tool row is replaced by one or more agent rows.
    pub fn takes_call(&self, call_id: &str) -> bool {
        self.by_call.contains_key(call_id)
    }

    /// Agents with no `call` and no known parent that sit at the end of `run`'s work.
    pub fn for_run_end(&self, run: &str) -> &[PlacedAgent] {
        self.at_run_end.get(run).map_or(&[], Vec::as_slice)
    }

    /// Run IDs that have trailing end-of-work agents, in host received order.
    pub fn runs_with_trailing_agents(&self) -> &[String] {
        &self.run_order
    }
}

/// Flat pre-order list of `agents` with nesting depths, preserving host order.
pub fn order_agents(agents: &[Agent]) -> Vec<PlacedAgent> {
    let refs: Vec<&Agent> = agents.iter().collect();
    order_agent_refs(&refs)
}

/// Flat pre-order list of one run's agents with nesting depths, preserving host order.
pub fn order_run(agents: &[Agent], run: &str) -> Vec<PlacedAgent> {
    let refs: Vec<&Agent> = agents.iter().filter(|agent| agent.run == run).collect();
    order_agent_refs(&refs)
}

/// Preserve nesting and host order within a previously selected group of agents.
pub fn order_agent_refs(refs: &[&Agent]) -> Vec<PlacedAgent> {
    let (roots, children) = build_forest(refs);
    let mut out = Vec::with_capacity(refs.len());
    for root in roots {
        collect_subtree(refs, &children, root, 0, &mut out);
    }
    out
}

fn build_forest(agents: &[&Agent]) -> (Vec<usize>, Vec<Vec<usize>>) {
    let n = agents.len();
    let index_by_id: HashMap<&str, usize> = agents
        .iter()
        .enumerate()
        .map(|(i, agent)| (agent.id.as_str(), i))
        .collect();
    let direct_parent: Vec<Option<usize>> = agents
        .iter()
        .map(|agent| {
            agent
                .parent
                .as_deref()
                .and_then(|parent| index_by_id.get(parent).copied())
        })
        .collect();

    // Break any cycle at its lowest index so every agent appears once.
    let mut effective_parent = direct_parent.clone();
    for start in 0..n {
        if direct_parent[start].is_none() {
            continue;
        }
        let mut visited = Vec::new();
        let mut cursor = Some(start);
        while let Some(node) = cursor {
            if visited.contains(&node) {
                if node == start && visited.iter().all(|&other| start <= other) {
                    effective_parent[start] = None;
                }
                break;
            }
            visited.push(node);
            cursor = direct_parent[node];
        }
    }

    let mut roots = Vec::new();
    let mut children = vec![Vec::new(); n];
    for (i, parent) in effective_parent.into_iter().enumerate() {
        match parent {
            Some(p) => children[p].push(i),
            None => roots.push(i),
        }
    }
    (roots, children)
}

fn collect_subtree(
    agents: &[&Agent],
    children: &[Vec<usize>],
    index: usize,
    depth: usize,
    out: &mut Vec<PlacedAgent>,
) {
    out.push(PlacedAgent {
        id: agents[index].id.clone(),
        depth,
    });
    for &child in &children[index] {
        collect_subtree(agents, children, child, depth + 1, out);
    }
}

/// Visual dot role for an agent row (no colours or sizes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentMark {
    /// Still dot while starting or running.
    Running,
    /// Hollow dot once ended or while paused.
    Ended,
    /// Failed dot when the agent failed.
    Failed,
}

impl AgentMark {
    pub fn for_state(state: AgentState) -> Self {
        match state {
            AgentState::Starting | AgentState::Running => Self::Running,
            AgentState::Failed => Self::Failed,
            AgentState::Paused
            | AgentState::Completed
            | AgentState::Stopped
            | AgentState::Unknown => Self::Ended,
        }
    }
}

/// What a running agent is doing, kept split so the UI can style `target` as code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoingView {
    pub name: String,
    pub target: Option<String>,
}

impl DoingView {
    fn from_wire(doing: &AgentDoing) -> Option<Self> {
        let verb = doing.name.trim();
        if verb.is_empty() {
            return None;
        }
        let target = doing
            .target
            .as_deref()
            .map(str::trim)
            .filter(|target| !target.is_empty())
            .map(display_text::escape);
        Some(Self {
            name: display_text::escape(verb),
            target,
        })
    }

    pub fn text(&self) -> String {
        match &self.target {
            Some(target) => format!("{} {target}", self.name),
            None => self.name.clone(),
        }
    }
}

/// Visible state word for an agent row, or `None` when the row shows no word.
pub fn state_word(state: AgentState) -> Option<&'static str> {
    match state {
        AgentState::Failed => Some("Failed"),
        AgentState::Stopped => Some("Stopped"),
        AgentState::Paused => Some("Paused"),
        AgentState::Starting
        | AgentState::Running
        | AgentState::Completed
        | AgentState::Unknown => None,
    }
}

fn spoken_state(state: AgentState) -> &'static str {
    match state {
        AgentState::Starting => "Starting",
        AgentState::Running => "Running",
        AgentState::Paused => "Paused",
        AgentState::Completed => "Finished",
        AgentState::Failed => "Failed",
        AgentState::Stopped => "Stopped",
        AgentState::Unknown => "No end was reported",
    }
}

/// Compact duration for a host-reported `elapsed_ms`.
pub fn format_elapsed(ms: u64) -> String {
    if ms < 1_000 {
        return format!("{ms}ms");
    }
    let total_secs = ms / 1_000;
    if total_secs < 60 {
        return format!("{total_secs}s");
    }
    let total_mins = total_secs / 60;
    let secs = total_secs % 60;
    if total_mins < 60 {
        return if secs == 0 {
            format!("{total_mins}m")
        } else {
            format!("{total_mins}m {secs}s")
        };
    }
    let hours = total_mins / 60;
    let mins = total_mins % 60;
    if mins == 0 {
        format!("{hours}h")
    } else {
        format!("{hours}h {mins}m")
    }
}

/// Human-readable count of reported agent steps.
pub fn format_steps(steps: u64) -> String {
    if steps == 1 {
        "1 step".into()
    } else {
        format!("{steps} steps")
    }
}

/// Human-readable count of reported agent tokens.
pub fn format_tokens(tokens: u64) -> String {
    if tokens == 1 {
        "1 token".into()
    } else {
        format!("{tokens} tokens")
    }
}

/// Presentation data for one agent row. No GPUI, colours, or sizes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentRow {
    pub id: String,
    pub kind: AgentKind,
    pub mark: AgentMark,
    /// Shown only when the agent names a harness different from the thread's own.
    pub harness: Option<HarnessId>,
    pub name: Option<String>,
    pub task: String,
    /// `Failed`, `Stopped`, `Paused`, or `None`.
    pub state_word: Option<&'static str>,
    /// Present only while starting or running and the host reported a current step.
    pub doing: Option<DoingView>,
    /// Present only once ended and the host reported `elapsed_ms`.
    pub elapsed: Option<String>,
    /// Host-reported step count; shown by the desktop only under a switch.
    pub steps: Option<u64>,
    /// Host-reported token count; shown by the desktop only under a switch.
    pub tokens: Option<u64>,
    /// Spoken description in words for assistive technology and hover text.
    pub accessible: String,
}

impl AgentRow {
    pub fn new(agent: &Agent, thread_harness: HarnessId) -> Self {
        let mark = AgentMark::for_state(agent.state);
        let harness = agent.harness.filter(|&harness| {
            agent.kind == AgentKind::Command
                && harness != HarnessId::Other
                && harness != thread_harness
        });
        let name = harness
            .map(HarnessId::label)
            .or(agent.name.as_deref())
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(display_text::escape);
        let task = display_text::escape(&agent.task);
        let state_word = state_word(agent.state);
        let doing = if agent.state.is_running() {
            agent.doing.as_ref().and_then(DoingView::from_wire)
        } else {
            None
        };
        let elapsed = if agent.state.has_reported_end() {
            agent.elapsed_ms.map(format_elapsed)
        } else {
            None
        };
        let accessible = accessible_description(
            name.as_deref(),
            &task,
            agent.state,
            doing.as_ref(),
            elapsed.as_deref(),
            agent.steps,
            agent.tokens,
        );
        Self {
            id: agent.id.clone(),
            kind: agent.kind,
            mark,
            harness,
            name,
            task,
            state_word,
            doing,
            elapsed,
            steps: agent.steps,
            tokens: agent.tokens,
            accessible,
        }
    }
}

fn accessible_description(
    name: Option<&str>,
    task: &str,
    state: AgentState,
    doing: Option<&DoingView>,
    elapsed: Option<&str>,
    steps: Option<u64>,
    tokens: Option<u64>,
) -> String {
    let mut parts = Vec::new();
    if let Some(name) = name {
        parts.push(name.to_owned());
    }
    if !task.is_empty() {
        parts.push(task.to_owned());
    }
    parts.push(spoken_state(state).to_owned());
    if let Some(doing) = doing {
        parts.push(doing.text());
    }
    if let Some(elapsed) = elapsed {
        parts.push(elapsed.to_owned());
    }
    if let Some(steps) = steps {
        parts.push(format_steps(steps));
    }
    if let Some(tokens) = tokens {
        parts.push(format_tokens(tokens));
    }
    parts.join(", ")
}

/// State line wording for the running agents of a turn.
///
/// A command with a `harness` counts as an agent. Plain commands are worded
/// only when no agent is running.
/// Supply host counts only when they cover this turn.
pub fn state_line_words<'a>(
    agents: impl IntoIterator<Item = &'a Agent>,
    turn_counts: Option<&ThreadAgents>,
    dropped: u64,
) -> Option<String> {
    if let Some(counts) = turn_counts {
        return running_words(counts.running, counts.commands, true);
    }
    let mut running = 0;
    let mut commands = 0;
    for agent in agents.into_iter().filter(|agent| agent.state.is_running()) {
        if agent.counts_as_agent() {
            running += 1;
        } else {
            commands += 1;
        }
    }
    running_words(running, commands, dropped == 0)
}

fn running_words(running: u64, commands: u64, exact: bool) -> Option<String> {
    let (count, singular, plural) = if running > 0 {
        (running, "agent working", "agents working")
    } else if commands > 0 {
        (commands, "command running", "commands running")
    } else {
        return None;
    };
    if !exact {
        Some(plural.into())
    } else if count == 1 {
        Some(format!("1 {singular}"))
    } else {
        Some(format!("{count} {plural}"))
    }
}

/// First-line count on a sidebar thread card, from `ThreadSummary.agents`.
pub fn card_count(summary: &ThreadAgents) -> Option<String> {
    if summary.running == 1 {
        Some("1 agent".into())
    } else if summary.running > 1 {
        Some(format!("{} agents", summary.running))
    } else if summary.commands == 1 {
        Some("1 command".into())
    } else if summary.commands > 1 {
        Some(format!("{} commands", summary.commands))
    } else {
        None
    }
}

/// One compact line drawn under an opened sidebar thread card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardLine {
    pub state_word: Option<&'static str>,
    pub depth: usize,
    pub id: String,
    pub kind: AgentKind,
    pub mark: AgentMark,
    pub harness: Option<HarnessId>,
    pub name: Option<String>,
    pub task: String,
    pub accessible: String,
}

impl CardLine {
    pub fn from_agent(agent: &Agent, thread_harness: HarnessId) -> Self {
        let row = AgentRow::new(agent, thread_harness);
        Self {
            depth: 0,
            state_word: row.state_word,
            id: row.id,
            kind: row.kind,
            mark: row.mark,
            harness: row.harness,
            name: row.name,
            task: row.task,
            accessible: row.accessible,
        }
    }
}

/// Bounded lines and overflow count for an opened sidebar card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardLines {
    pub lines: Vec<CardLine>,
    pub more: u64,
    pub more_label: Option<String>,
}

/// Which `thread_agents` list the caller requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyScope {
    Latest,
    Page,
}

/// State of an opened sidebar card's agent list.
///
/// While open, lines are only added (an ended agent keeps its line with its
/// ended mark) until the caller signals a new turn or closes the card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenedCard {
    open: bool,
    agents: AgentStore,
    pending_detail: HashSet<String>,
    generation: u64,
    latest_revision: u64,
    page_revision: u64,
    row_revisions: HashMap<String, u64>,
    dropped: u64,
}

impl OpenedCard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn opened() -> Self {
        let mut card = Self::new();
        card.open();
        card
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        if !self.open {
            self.generation += 1;
            self.open = true;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.clear_lines();
    }

    /// Clear retained lines when a new turn starts, without closing the card.
    pub fn new_turn(&mut self) {
        self.generation += 1;
        self.clear_lines();
    }

    fn clear_lines(&mut self) {
        self.agents.clear();
        self.pending_detail.clear();
        self.row_revisions.clear();
        self.latest_revision = 0;
        self.page_revision = 0;
        self.dropped = 0;
    }

    /// Capture this when issuing a list or detail request.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Merge rows for the latest run, earlier running agents, and retained lines.
    pub fn update(&mut self, incoming: &[Agent], latest_run: &str, dropped: u64) {
        if self.open {
            self.dropped = self.dropped.max(dropped);
            self.update_lines(incoming, Some(latest_run), None, false);
        }
    }

    fn update_lines(
        &mut self,
        incoming: &[Agent],
        latest_run: Option<&str>,
        revision: Option<u64>,
        stale_scope: bool,
    ) {
        let mut rows = Vec::new();
        for agent in incoming {
            if latest_run.is_some_and(|run| agent.run != run)
                && !agent.state.is_running()
                && self.agents.get(&agent.id).is_none()
            {
                continue;
            }
            if let Some(revision) = revision {
                if stale_scope && !agent.state.has_reported_end() {
                    continue;
                }
                if revision >= self.latest_revision || agent.state.has_reported_end() {
                    self.pending_detail.remove(&agent.id);
                }
                let last = self.row_revisions.entry(agent.id.clone()).or_default();
                if revision < *last && !agent.state.has_reported_end() {
                    // Keep the shared row as an anchor for latest-only rows around it.
                    if let Some(current) = self.agents.get(&agent.id) {
                        rows.push(current.clone());
                    }
                    continue;
                }
                *last = (*last).max(revision);
            } else {
                self.pending_detail.remove(&agent.id);
            }
            rows.push(agent.clone());
        }
        self.agents.merge(rows);
    }

    /// Apply a list issued with the given scope and generation.
    pub fn update_from_reply(
        &mut self,
        reply: &ThreadAgentsReply,
        scope: ReplyScope,
        latest_run: &str,
        generation: u64,
    ) {
        if !self.open || generation != self.generation {
            return;
        }
        let revision = match scope {
            ReplyScope::Latest => &mut self.latest_revision,
            ReplyScope::Page => &mut self.page_revision,
        };
        let stale_scope = reply.revision < *revision;
        *revision = (*revision).max(reply.revision);
        if scope == ReplyScope::Latest && !stale_scope {
            self.dropped = reply.dropped;
            self.pending_detail.extend(
                self.agents
                    .agents()
                    .iter()
                    .filter(|agent| !agent.state.is_ended())
                    .map(|agent| agent.id.clone()),
            );
        }
        // A cold card may have no snapshot to name the latest run.
        let known_run =
            (scope != ReplyScope::Latest || !latest_run.is_empty()).then_some(latest_run);
        self.update_lines(&reply.agents, known_run, Some(reply.revision), stale_scope);
    }

    /// Retained starting, running, or paused lines omitted from the latest list, in card order.
    pub fn needs_detail(&self) -> Vec<String> {
        self.agents
            .agents()
            .iter()
            .filter(|agent| self.pending_detail.contains(&agent.id))
            .map(|agent| agent.id.clone())
            .collect()
    }

    /// Refresh an omitted line from the detail the caller requested for it.
    pub fn apply_detail(&mut self, reply: &ThreadAgentReply, generation: u64) {
        if self.open && generation == self.generation && self.pending_detail.remove(&reply.agent.id)
        {
            self.agents.merge(vec![reply.agent.clone()]);
        }
    }

    /// Up to six visible lines plus `N more` when recorded or dropped agents overflow.
    pub fn lines(&self, thread_harness: HarnessId) -> CardLines {
        if !self.open {
            return CardLines::default();
        }
        let visible = &self.agents.agents()[..self.agents.len().min(CARD_LINE_LIMIT)];
        let lines = order_agents(visible)
            .into_iter()
            .filter_map(|placed| {
                let mut line = CardLine::from_agent(self.agents.get(&placed.id)?, thread_harness);
                line.depth = placed.depth;
                Some(line)
            })
            .collect();
        let hidden = self.agents.len().saturating_sub(CARD_LINE_LIMIT) as u64;
        let more = hidden.saturating_add(self.dropped);
        let more_label = (more > 0).then(|| format!("{more} more"));
        CardLines {
            lines,
            more,
            more_label,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn agent(id: &str, run: &str, state: AgentState) -> Agent {
        Agent {
            id: id.into(),
            kind: AgentKind::Agent,
            state,
            task: format!("Task for {id}"),
            run: run.into(),
            started_at: 1_764_950_000_000,
            ended_at: None,
            call: None,
            parent: None,
            name: Some("Explore".into()),
            doing: None,
            note: None,
            model: None,
            effort: None,
            steps: None,
            tokens: None,
            elapsed_ms: None,
            background: None,
            harness: None,
        }
    }

    fn command(id: &str, run: &str, state: AgentState, harness: Option<HarnessId>) -> Agent {
        Agent {
            id: id.into(),
            kind: AgentKind::Command,
            state,
            task: format!("cmd {id}"),
            run: run.into(),
            started_at: 1_764_950_000_000,
            ended_at: None,
            call: None,
            parent: None,
            name: None,
            doing: None,
            note: None,
            model: None,
            effort: None,
            steps: None,
            tokens: None,
            elapsed_ms: None,
            background: Some(true),
            harness,
        }
    }

    #[test]
    fn report_arrives_late_twice_or_never() {
        let mut store = AgentStore::new();
        // Report never arrives for call `c_never`; no row takes its place.
        assert!(!store.placement().takes_call("c_late"));
        assert!(!store.placement().takes_call("c_never"));

        // Report arrives late for `c_late`: the call's row becomes the agent's.
        let mut late = agent("a1", "r1", AgentState::Running);
        late.call = Some("c_late".into());
        store.apply(vec![late.clone()], false);
        let placed = store.placement();
        assert!(placed.takes_call("c_late"));
        assert!(!placed.takes_call("c_never"));
        assert_eq!(
            placed.for_call("c_late"),
            [PlacedAgent {
                id: "a1".into(),
                depth: 0,
            }]
        );

        // Same report arrives twice (both in one list and across updates): stays one agent.
        let mut finished = late.clone();
        finished.state = AgentState::Completed;
        store.apply(vec![late, finished.clone()], false);
        assert_eq!(store.len(), 1);
        assert_eq!(store.get("a1").unwrap().state, AgentState::Completed);

        store.apply(vec![finished], false);
        assert_eq!(store.len(), 1);
        assert_eq!(store.placement().for_call("c_late").len(), 1);
    }

    #[test]
    fn truncated_list_keeps_absent_agents_without_ending_them() {
        let mut store = AgentStore::new();
        let a1 = agent("a1", "r1", AgentState::Running);
        let a2 = agent("a2", "r1", AgentState::Running);
        store.apply(vec![a1.clone(), a2], false);
        assert_eq!(store.len(), 2);

        // Truncated snapshot omits `a2`: `a2` stays in the store and stays Running.
        let mut a1_done = a1;
        a1_done.state = AgentState::Completed;
        let a3 = agent("a3", "r1", AgentState::Starting);
        store.apply(vec![a1_done, a3], true);
        assert_eq!(store.len(), 3);
        assert_eq!(store.get("a1").unwrap().state, AgentState::Completed);
        assert_eq!(store.get("a2").unwrap().state, AgentState::Running);
        assert_eq!(store.get("a3").unwrap().state, AgentState::Starting);
        let ids: Vec<&str> = store.agents().iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2", "a3"]);

        // A complete snapshot for a newer run also preserves unrelated history.
        let a4 = agent("a4", "r2", AgentState::Running);
        store.apply(vec![a4], false);
        assert_eq!(store.len(), 4);
        assert!(!store.is_empty());
        assert_eq!(store.get("a1").unwrap().state, AgentState::Completed);
        assert_eq!(store.for_run("r1").count(), 3);
        store.clear();
        assert!(store.is_empty());
    }

    #[test]
    fn unknown_parent_starts_at_top_level_and_moves_under_parent_when_it_arrives() {
        let mut store = AgentStore::new();
        let mut child = agent("child", "r1", AgentState::Running);
        child.parent = Some("parent".into());
        let mut grandchild = agent("grandchild", "r1", AgentState::Running);
        grandchild.parent = Some("child".into());
        store.apply(vec![child.clone(), grandchild.clone()], false);

        // Parent not known yet: `child` sits at top level of `r1` with `grandchild` under it.
        let placed = store.placement();
        assert_eq!(placed.for_call("c_parent"), []);
        assert_eq!(
            placed.for_run_end("r1"),
            [
                PlacedAgent {
                    id: "child".into(),
                    depth: 0,
                },
                PlacedAgent {
                    id: "grandchild".into(),
                    depth: 1,
                },
            ]
        );

        // Parent arrives on call `c_parent`: `child` and `grandchild` move under it.
        let mut parent = agent("parent", "r1", AgentState::Running);
        parent.call = Some("c_parent".into());
        store.apply(vec![child, grandchild, parent], false);

        let placed = store.placement();
        assert_eq!(placed.for_run_end("r1"), []);
        assert_eq!(
            placed.for_call("c_parent"),
            [
                PlacedAgent {
                    id: "parent".into(),
                    depth: 0,
                },
                PlacedAgent {
                    id: "child".into(),
                    depth: 1,
                },
                PlacedAgent {
                    id: "grandchild".into(),
                    depth: 2,
                },
            ]
        );
    }

    fn placed_ids(rows: &[PlacedAgent]) -> Vec<(&str, usize)> {
        rows.iter()
            .map(|row| (row.id.as_str(), row.depth))
            .collect()
    }

    #[test]
    fn reparenting_moves_the_whole_subtree_between_calls() {
        let mut p = agent("P", "r", AgentState::Running);
        p.call = Some("call_p".into());
        let mut q = agent("Q", "r", AgentState::Running);
        q.call = Some("call_q".into());
        let mut child = agent("C", "r", AgentState::Running);
        child.parent = Some("P".into());
        let mut grandchild = agent("G", "r", AgentState::Running);
        grandchild.parent = Some("C".into());
        let mut store = AgentStore::new();
        store.merge(vec![p, q, child.clone(), grandchild]);
        let placement = store.placement();
        assert_eq!(
            placed_ids(placement.for_call("call_p")),
            [("P", 0), ("C", 1), ("G", 2)]
        );
        assert_eq!(placed_ids(placement.for_call("call_q")), [("Q", 0)]);

        child.parent = Some("Q".into());
        store.merge(vec![child]);
        let placement = store.placement();
        assert_eq!(placed_ids(placement.for_call("call_p")), [("P", 0)]);
        assert_eq!(
            placed_ids(placement.for_call("call_q")),
            [("Q", 0), ("C", 1), ("G", 2)]
        );
    }

    #[test]
    fn overlapping_lists_and_older_pages_use_host_order_with_equal_timestamps() {
        let for_call = |id| {
            let mut entry = agent(id, "run", AgentState::Running);
            entry.call = Some("call".into());
            entry
        };
        let mut store = AgentStore::new();
        store.apply(vec![for_call("B"), for_call("D")], true);
        store.merge(vec![
            for_call("A"),
            for_call("B"),
            for_call("C"),
            for_call("D"),
        ]);
        assert_eq!(
            placed_ids(store.placement().for_call("call")),
            [("A", 0), ("B", 0), ("C", 0), ("D", 0)]
        );

        store.merge(vec![for_call("C"), for_call("B")]);
        store.prepend_page(vec![for_call("Y"), for_call("Z"), for_call("A")]);
        store.prepend_page(vec![for_call("X")]);
        assert_eq!(
            placed_ids(store.placement().for_call("call")),
            [
                ("X", 0),
                ("Y", 0),
                ("Z", 0),
                ("A", 0),
                ("C", 0),
                ("B", 0),
                ("D", 0)
            ]
        );
    }

    #[test]
    fn older_pages_keep_the_retained_prefix_and_prepend_disjoint_rows_in_order() {
        let rows = |ids: &[&str]| {
            ids.iter()
                .map(|id| agent(id, "r", AgentState::Running))
                .collect()
        };
        let mut store = AgentStore::new();
        store.merge(rows(&["A", "E", "F"]));
        store.prepend_page(rows(&["B", "C", "D", "E"]));
        assert_eq!(store.agents(), rows(&["A", "B", "C", "D", "E", "F"]));

        store.prepend_page(rows(&["X", "Y"]));
        assert_eq!(
            store.agents(),
            rows(&["X", "Y", "A", "B", "C", "D", "E", "F"])
        );
    }

    #[test]
    fn unknown_ignores_progress_and_accepts_a_reported_end_in_any_list() {
        for update in [
            AgentStore::merge,
            |store: &mut AgentStore, rows| store.apply(rows, false),
            AgentStore::prepend_page,
        ] {
            for end in [
                AgentState::Completed,
                AgentState::Failed,
                AgentState::Stopped,
            ] {
                let mut store = AgentStore::new();
                let unknown = agent("a", "r", AgentState::Unknown);
                store.merge(vec![unknown.clone()]);
                for progress in [
                    AgentState::Starting,
                    AgentState::Running,
                    AgentState::Paused,
                ] {
                    update(&mut store, vec![agent("a", "r", progress)]);
                    assert_eq!(store.get("a"), Some(&unknown));
                }
                let ended = agent("a", "r", end);
                update(&mut store, vec![ended.clone()]);
                assert_eq!(store.get("a"), Some(&ended));
                update(&mut store, vec![unknown]);
                assert_eq!(store.get("a"), Some(&ended));
            }
        }
    }

    #[test]
    fn a_reported_end_survives_late_progress_in_any_list() {
        for end in [
            AgentState::Completed,
            AgentState::Failed,
            AgentState::Stopped,
        ] {
            let ended = agent("a", "r", end);
            let mut store = AgentStore::new();
            store.merge(vec![ended.clone()]);
            store.apply(vec![agent("a", "r", AgentState::Running)], false);
            store.prepend_page(vec![agent("a", "r", AgentState::Starting)]);
            assert_eq!(store.get("a"), Some(&ended));
        }
    }

    #[test]
    fn placement_groups_uncalled_agents_by_run_in_received_order_and_breaks_cycles() {
        let mut a1 = agent("a1", "r1", AgentState::Completed);
        a1.call = Some("c1".into());
        let mut a2 = agent("a2", "r1", AgentState::Running);
        a2.call = Some("c1".into());
        let u1 = agent("u1", "r1", AgentState::Running);
        let u2 = agent("u2", "r2", AgentState::Running);
        let u3 = agent("u3", "r1", AgentState::Completed);

        let placed = ConversationPlacement::build(&[a1, a2, u1, u2, u3]);
        assert_eq!(
            placed.for_call("c1"),
            [
                PlacedAgent {
                    id: "a1".into(),
                    depth: 0,
                },
                PlacedAgent {
                    id: "a2".into(),
                    depth: 0,
                },
            ]
        );
        assert_eq!(placed.runs_with_trailing_agents(), ["r1", "r2"]);
        assert_eq!(
            placed.for_run_end("r1"),
            [
                PlacedAgent {
                    id: "u1".into(),
                    depth: 0,
                },
                PlacedAgent {
                    id: "u3".into(),
                    depth: 0,
                },
            ]
        );
        assert_eq!(
            placed.for_run_end("r2"),
            [PlacedAgent {
                id: "u2".into(),
                depth: 0,
            }]
        );

        // Cyclic parents never loop and emit each agent once.
        let mut c1 = agent("c1", "r1", AgentState::Running);
        c1.parent = Some("c2".into());
        let mut c2 = agent("c2", "r1", AgentState::Running);
        c2.parent = Some("c1".into());
        let ordered = order_agents(&[c1, c2]);
        assert_eq!(
            ordered,
            [
                PlacedAgent {
                    id: "c1".into(),
                    depth: 0,
                },
                PlacedAgent {
                    id: "c2".into(),
                    depth: 1,
                },
            ]
        );
    }

    #[test]
    fn unknown_state_row_has_hollow_mark_no_word_and_says_no_end_was_reported() {
        let mut a = agent("a1", "r1", AgentState::Unknown);
        a.doing = Some(AgentDoing {
            name: "read".into(),
            target: Some("src/lib.rs".into()),
        });
        a.ended_at = None;
        a.elapsed_ms = Some(22_000);

        let row = AgentRow::new(&a, HarnessId::Claude);
        assert_eq!(row.mark, AgentMark::Ended);
        assert_eq!(row.state_word, None);
        assert_eq!(row.doing, None);
        assert_eq!(row.elapsed, None);
        assert!(row.accessible.contains("No end was reported"));
    }

    #[test]
    fn row_data_respects_state_doing_elapsed_and_counts() {
        let mut running = agent("a1", "r1", AgentState::Running);
        running.doing = Some(AgentDoing {
            name: "read".into(),
            target: Some("src/main.rs".into()),
        });
        running.elapsed_ms = Some(22_000);
        running.steps = Some(8);
        running.tokens = Some(19_600);

        let row = AgentRow::new(&running, HarnessId::Claude);
        assert_eq!(row.mark, AgentMark::Running);
        assert_eq!(row.state_word, None);
        assert_eq!(
            row.doing,
            Some(DoingView {
                name: "read".into(),
                target: Some("src/main.rs".into()),
            })
        );
        // Elapsed is shown only once ended, even if reported while running.
        assert_eq!(row.elapsed, None);
        assert_eq!(row.steps, Some(8));
        assert_eq!(row.tokens, Some(19_600));
        assert!(row.accessible.contains("Running"));
        assert!(row.accessible.contains("read src/main.rs"));
        assert!(row.accessible.contains("8 steps"));
        assert!(row.accessible.contains("19600 tokens"));

        // Ended without elapsed_ms never infers elapsed from started_at/ended_at.
        let mut ended_no_ms = agent("a2", "r1", AgentState::Completed);
        ended_no_ms.ended_at = Some(ended_no_ms.started_at + 10_000);
        let row = AgentRow::new(&ended_no_ms, HarnessId::Claude);
        assert_eq!(row.mark, AgentMark::Ended);
        assert_eq!(row.state_word, None);
        assert_eq!(row.elapsed, None);

        // Ended with elapsed_ms shows formatted elapsed time and state word where defined.
        let mut failed = agent("a3", "r1", AgentState::Failed);
        failed.elapsed_ms = Some(28_000);
        let row = AgentRow::new(&failed, HarnessId::Claude);
        assert_eq!(row.mark, AgentMark::Failed);
        assert_eq!(row.state_word, Some("Failed"));
        assert_eq!(row.elapsed.as_deref(), Some("28s"));

        let stopped = AgentRow::new(&agent("a4", "r1", AgentState::Stopped), HarnessId::Claude);
        assert_eq!(stopped.mark, AgentMark::Ended);
        assert_eq!(stopped.state_word, Some("Stopped"));

        let paused = AgentRow::new(&agent("a5", "r1", AgentState::Paused), HarnessId::Claude);
        assert_eq!(paused.mark, AgentMark::Ended);
        assert_eq!(paused.state_word, Some("Paused"));
        assert_eq!(paused.doing, None);
        assert_eq!(paused.elapsed, None);
    }

    #[test]
    fn harness_is_shown_only_when_it_differs_from_the_threads_harness() {
        let mut same = command("c1", "r1", AgentState::Running, Some(HarnessId::Claude));
        same.name = Some("Shell".into());
        let same_row = AgentRow::new(&same, HarnessId::Claude);
        assert_eq!(same_row.harness, None);
        assert_eq!(same_row.name.as_deref(), Some("Shell"));

        let mut different = command("c2", "r1", AgentState::Running, Some(HarnessId::Codex));
        different.name = Some("Shell".into());
        let diff_row = AgentRow::new(&different, HarnessId::Claude);
        assert_eq!(diff_row.harness, Some(HarnessId::Codex));
        assert_eq!(diff_row.name.as_deref(), Some("Codex"));
        assert!(diff_row.accessible.starts_with("Codex, "));

        let unknown_other = command("c3", "r1", AgentState::Running, Some(HarnessId::Other));
        let other_row = AgentRow::new(&unknown_other, HarnessId::Claude);
        assert_eq!(other_row.harness, None);
        assert_eq!(other_row.name, None);
    }

    #[test]
    fn state_line_words_and_card_counts_for_agents_commands_and_both() {
        // Empty / non-running.
        let empty: [Agent; 0] = [];
        assert_eq!(state_line_words(&empty, None, 0), None);
        let ended = [
            agent("a1", "r1", AgentState::Completed),
            agent("a2", "r1", AgentState::Paused),
            command("c1", "r1", AgentState::Unknown, None),
        ];
        assert_eq!(state_line_words(&ended, None, 0), None);

        // Agents only.
        let words = |list: &[Agent]| state_line_words(list, None, 0);
        let one_agent = [agent("a1", "r1", AgentState::Running)];
        assert_eq!(words(&one_agent).as_deref(), Some("1 agent working"));
        let three_agents = [
            agent("a1", "r1", AgentState::Running),
            agent("a2", "r1", AgentState::Starting),
            command("c1", "r1", AgentState::Running, Some(HarnessId::Codex)),
        ];
        assert_eq!(words(&three_agents).as_deref(), Some("3 agents working"));

        // Commands only.
        let one_cmd = [command("c1", "r1", AgentState::Running, None)];
        assert_eq!(words(&one_cmd).as_deref(), Some("1 command running"));
        let two_cmds = [
            command("c1", "r1", AgentState::Running, None),
            command("c2", "r1", AgentState::Starting, None),
        ];
        assert_eq!(words(&two_cmds).as_deref(), Some("2 commands running"));

        // Both running: agents win; command with harness counts as an agent.
        let both = [
            agent("a1", "r1", AgentState::Running),
            command("c1", "r1", AgentState::Running, None),
        ];
        assert_eq!(words(&both).as_deref(), Some("1 agent working"));

        let mixed = [
            command("c1", "r1", AgentState::Running, Some(HarnessId::Pi)),
            command("c2", "r1", AgentState::Running, None),
        ];
        assert_eq!(words(&mixed).as_deref(), Some("1 agent working"));

        // Summary card counts.
        assert_eq!(
            card_count(&ThreadAgents {
                running: 0,
                commands: 0,
                revision: 0,
            }),
            None
        );
        assert_eq!(
            card_count(&ThreadAgents {
                running: 1,
                commands: 0,
                revision: 1,
            })
            .as_deref(),
            Some("1 agent")
        );
        assert_eq!(
            card_count(&ThreadAgents {
                running: 3,
                commands: 0,
                revision: 3,
            })
            .as_deref(),
            Some("3 agents")
        );
        assert_eq!(
            card_count(&ThreadAgents {
                running: 0,
                commands: 1,
                revision: 1,
            })
            .as_deref(),
            Some("1 command")
        );
        assert_eq!(
            card_count(&ThreadAgents {
                running: 0,
                commands: 2,
                revision: 2,
            })
            .as_deref(),
            Some("2 commands")
        );
        assert_eq!(
            card_count(&ThreadAgents {
                running: 2,
                commands: 4,
                revision: 6,
            })
            .as_deref(),
            Some("2 agents")
        );
    }

    #[test]
    fn state_line_uses_turn_counts_and_omits_uncertain_numbers() {
        let agents: Vec<_> = (0..64)
            .map(|id| agent(&id.to_string(), "r", AgentState::Running))
            .collect();
        let counts = ThreadAgents {
            running: 65,
            commands: 1,
            revision: 8,
        };
        assert_eq!(
            state_line_words(&agents, Some(&counts), 1).as_deref(),
            Some("65 agents working")
        );
        assert_eq!(
            state_line_words(&agents, None, 1).as_deref(),
            Some("agents working")
        );
        let commands = [command("c", "r", AgentState::Running, None)];
        assert_eq!(
            state_line_words(&commands, None, 1).as_deref(),
            Some("commands running")
        );
        assert_eq!(state_line_words([], None, 1), None);
        assert_eq!(
            state_line_words(&agents, Some(&ThreadAgents::default()), 1),
            None
        );
    }

    fn list(agents: Vec<Agent>, revision: u64) -> ThreadAgentsReply {
        ThreadAgentsReply {
            schema: 1,
            agents,
            revision,
            before: None,
            dropped: 0,
        }
    }

    #[test]
    fn page_dropped_never_counts_toward_the_latest_run() {
        let mut card = OpenedCard::opened();
        let mut latest = list(vec![], 7);
        latest.dropped = 1;
        let mut page = list(vec![], 8);
        page.dropped = 5;
        card.update_from_reply(&latest, ReplyScope::Latest, "run", card.generation());
        card.update_from_reply(&page, ReplyScope::Page, "run", card.generation());
        assert_eq!(card.lines(HarnessId::Other).more, 1);
    }

    #[test]
    fn later_page_revision_does_not_suppress_latest_only_rows_or_rewind_shared_rows() {
        let mut card = OpenedCard::opened();
        let page = list(vec![agent("shared", "run", AgentState::Paused)], 8);
        let latest = list(
            vec![
                agent("latest", "run", AgentState::Starting),
                agent("shared", "run", AgentState::Running),
            ],
            7,
        );
        card.update_from_reply(&page, ReplyScope::Page, "run", card.generation());
        card.update_from_reply(&latest, ReplyScope::Latest, "run", card.generation());
        assert_eq!(card.agents.get("latest"), Some(&latest.agents[0]));
        assert_eq!(card.agents.get("shared"), Some(&page.agents[0]));
        assert!(card.needs_detail().is_empty());
        assert_eq!(card.agents.agents()[0].id, "latest");
        let end = list(vec![agent("shared", "run", AgentState::Stopped)], 6);
        card.update_from_reply(&end, ReplyScope::Latest, "run", card.generation());
        assert_eq!(card.agents.get("shared"), Some(&end.agents[0]));
    }

    #[test]
    fn oldest_page_does_not_request_detail_for_an_absent_line() {
        let mut card = OpenedCard::opened();
        let generation = card.generation();
        let a = agent("A", "r1", AgentState::Running);
        let b = agent("B", "r1", AgentState::Running);
        card.update(&[a.clone(), b], "r1", 0);
        let before = card.lines(HarnessId::Claude);
        let oldest_page = list(vec![a], 1);
        card.update_from_reply(&oldest_page, ReplyScope::Page, "r1", generation);
        assert_eq!(card.lines(HarnessId::Claude), before);
        assert!(card.needs_detail().is_empty());
    }

    #[test]
    fn omitted_paused_line_settles_when_detail_reports_completion() {
        let mut card = OpenedCard::opened();
        let generation = card.generation();
        card.update(&[agent("A", "old", AgentState::Running)], "current", 0);
        card.update(&[agent("A", "old", AgentState::Paused)], "current", 0);
        card.update_from_reply(&list(vec![], 1), ReplyScope::Latest, "current", generation);
        assert_eq!(card.needs_detail(), ["A"]);
        assert!(
            card.lines(HarnessId::Claude).lines[0]
                .accessible
                .contains("Paused")
        );

        let detail = ThreadAgentReply {
            schema: 1,
            agent: agent("A", "old", AgentState::Completed),
            prompt: None,
            result: None,
            steps: vec![],
            steps_total: None,
        };
        card.apply_detail(&detail, generation);
        assert!(card.needs_detail().is_empty());
        assert_eq!(
            card.lines(HarnessId::Claude).lines,
            [CardLine::from_agent(&detail.agent, HarnessId::Claude)]
        );
    }

    #[test]
    fn card_keeps_unknown_until_a_reported_end_arrives() {
        for end in [
            AgentState::Completed,
            AgentState::Failed,
            AgentState::Stopped,
        ] {
            let mut card = OpenedCard::opened();
            let unknown = agent("a", "r", AgentState::Unknown);
            card.update(std::slice::from_ref(&unknown), "r", 0);
            for progress in [
                AgentState::Starting,
                AgentState::Running,
                AgentState::Paused,
            ] {
                card.update(&[agent("a", "r", progress)], "r", 0);
                assert_eq!(
                    card.lines(HarnessId::Claude).lines,
                    [CardLine::from_agent(&unknown, HarnessId::Claude)]
                );
            }
            let ended = agent("a", "r", end);
            card.update(std::slice::from_ref(&ended), "r", 0);
            assert_eq!(
                card.lines(HarnessId::Claude).lines,
                [CardLine::from_agent(&ended, HarnessId::Claude)]
            );
        }
    }

    #[test]
    fn omitted_running_line_waits_for_detail_to_show_its_end() {
        let mut card = OpenedCard::opened();
        let generation = card.generation();
        let start = list(vec![agent("old", "r1", AgentState::Running)], 7);
        card.update_from_reply(&start, ReplyScope::Latest, "r2", generation);
        let before = card.lines(HarnessId::Claude);
        let mut partial = list(vec![], 8);
        partial.before = Some("cursor".into());
        card.update_from_reply(&partial, ReplyScope::Page, "r2", generation);
        assert!(card.needs_detail().is_empty());

        card.update_from_reply(&list(vec![], 9), ReplyScope::Latest, "r2", generation);
        assert_eq!(card.lines(HarnessId::Claude), before);
        assert_eq!(card.needs_detail(), ["old"]);
        let detail = ThreadAgentReply {
            schema: 1,
            agent: agent("old", "r1", AgentState::Failed),
            prompt: None,
            result: None,
            steps: vec![],
            steps_total: None,
        };
        card.apply_detail(&detail, generation);
        let lines = card.lines(HarnessId::Claude).lines;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].id, "old");
        assert_eq!(lines[0].mark, AgentMark::Failed);
        assert!(lines[0].accessible.contains("Failed"));
        assert!(card.needs_detail().is_empty());
    }

    #[test]
    fn stale_list_cannot_revert_an_end_or_populate_a_reset_card() {
        let mut card = OpenedCard::opened();
        let first = card.generation();
        let failed = list(vec![agent("a", "r1", AgentState::Failed)], 8);
        let mut stale = list(vec![agent("a", "r1", AgentState::Running)], 7);
        stale.dropped = 4;
        card.update_from_reply(&failed, ReplyScope::Latest, "r1", first);
        let before = card.lines(HarnessId::Claude);
        card.update_from_reply(&stale, ReplyScope::Latest, "r1", first);
        assert_eq!(card.lines(HarnessId::Claude), before);
        card.update(&stale.agents, "r1", 0);
        assert_eq!(card.lines(HarnessId::Claude), before);

        card.new_turn();
        card.update_from_reply(&failed, ReplyScope::Latest, "r1", first);
        assert!(card.lines(HarnessId::Claude).lines.is_empty());
        let second = card.generation();
        card.close();
        card.open();
        card.update_from_reply(&failed, ReplyScope::Latest, "r1", second);
        assert!(card.lines(HarnessId::Claude).lines.is_empty());
        card.update_from_reply(&failed, ReplyScope::Latest, "r1", card.generation());
        assert_eq!(card.lines(HarnessId::Claude), before);
    }

    #[test]
    fn empty_latest_turn_only_adds_running_agents_from_previous_turns() {
        let mut card = OpenedCard::opened();
        card.update(
            &[
                agent("paused", "old", AgentState::Paused),
                agent("running", "old", AgentState::Running),
            ],
            "empty",
            0,
        );
        let lines = card.lines(HarnessId::Claude).lines;
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].id, "running");
    }

    #[test]
    fn opened_card_keeps_ended_lines_until_new_turn_or_close() {
        let mut card = OpenedCard::new();
        // Closed card ignores updates and shows no lines.
        card.update(&[agent("a1", "r1", AgentState::Running)], "r1", 0);
        assert!(!card.is_open());
        assert!(card.lines(HarnessId::Claude).lines.is_empty());

        // Open card on run `r2`: includes `r2`'s agents plus `r1`'s still-running agent,
        // skipping `r1`'s already-ended agent.
        card.open();
        let initial = [
            agent("old_done", "r1", AgentState::Completed),
            agent("old_live", "r1", AgentState::Running),
            agent("cur_live", "r2", AgentState::Running),
        ];
        card.update(&initial, "r2", 0);
        let view = card.lines(HarnessId::Claude);
        let ids: Vec<&str> = view.lines.iter().map(|line| line.id.as_str()).collect();
        assert_eq!(ids, ["old_live", "cur_live"]);
        assert_eq!(view.lines[0].mark, AgentMark::Running);
        assert_eq!(view.lines[1].mark, AgentMark::Running);

        // `old_live` ends and `cur_live` fails, while a new agent joins `r2`.
        // Both ended agents keep their lines with updated marks.
        let after_end = [
            agent("old_live", "r1", AgentState::Completed),
            agent("cur_live", "r2", AgentState::Failed),
            agent("cur_new", "r2", AgentState::Running),
        ];
        card.update(&after_end, "r2", 0);
        let view = card.lines(HarnessId::Claude);
        let summary: Vec<(&str, AgentMark)> = view
            .lines
            .iter()
            .map(|line| (line.id.as_str(), line.mark))
            .collect();
        assert_eq!(
            summary,
            [
                ("old_live", AgentMark::Ended),
                ("cur_live", AgentMark::Failed),
                ("cur_new", AgentMark::Running),
            ]
        );

        // Even if a later `run: "latest"` reply omits `old_live`, it keeps its line while open.
        card.update(
            &[
                agent("cur_live", "r2", AgentState::Failed),
                agent("cur_new", "r2", AgentState::Running),
            ],
            "r2",
            0,
        );
        assert_eq!(card.lines(HarnessId::Claude).lines.len(), 3);

        // New turn clears the list (card stays open); `r3` plus still-running `cur_new` appear.
        card.new_turn();
        assert!(card.is_open());
        assert!(card.lines(HarnessId::Claude).lines.is_empty());
        card.update(
            &[
                agent("old_live", "r1", AgentState::Completed),
                agent("cur_live", "r2", AgentState::Failed),
                agent("cur_new", "r2", AgentState::Running),
                agent("r3_agent", "r3", AgentState::Starting),
            ],
            "r3",
            0,
        );
        let lines = card.lines(HarnessId::Claude);
        let ids: Vec<&str> = lines.lines.iter().map(|line| line.id.as_str()).collect();
        assert_eq!(ids, ["cur_new", "r3_agent"]);

        // Closing the card clears everything.
        card.close();
        assert!(!card.is_open());
        assert!(card.lines(HarnessId::Claude).lines.is_empty());
    }

    #[test]
    fn opened_card_caps_at_six_lines_and_includes_dropped_in_more_count() {
        let mut card = OpenedCard::opened();
        let reply = ThreadAgentsReply {
            schema: 1,
            agents: (1..=8)
                .map(|i| agent(&format!("a{i}"), "r1", AgentState::Running))
                .collect(),
            before: None,
            revision: 8,
            dropped: 3,
        };
        card.update_from_reply(&reply, ReplyScope::Latest, "r1", card.generation());
        let view = card.lines(HarnessId::Claude);
        assert_eq!(view.lines.len(), CARD_LINE_LIMIT);
        let ids: Vec<&str> = view.lines.iter().map(|line| line.id.as_str()).collect();
        assert_eq!(ids, ["a1", "a2", "a3", "a4", "a5", "a6"]);
        // 2 recorded beyond 6 + 3 dropped = 5 more.
        assert_eq!(view.more, 5);
        assert_eq!(view.more_label.as_deref(), Some("5 more"));

        // Fewer than six recorded agents with non-zero `dropped` still reports `N more`.
        card.new_turn();
        let small = ThreadAgentsReply {
            schema: 1,
            agents: vec![agent("b1", "r2", AgentState::Running)],
            before: None,
            revision: 9,
            dropped: 2,
        };
        card.update_from_reply(&small, ReplyScope::Latest, "r2", card.generation());
        let view = card.lines(HarnessId::Claude);
        assert_eq!(view.lines.len(), 1);
        assert_eq!(view.more, 2);
        assert_eq!(view.more_label.as_deref(), Some("2 more"));
    }

    #[test]
    fn format_elapsed_covers_milliseconds_seconds_minutes_and_hours() {
        assert_eq!(format_elapsed(0), "0ms");
        assert_eq!(format_elapsed(450), "450ms");
        assert_eq!(format_elapsed(1_000), "1s");
        assert_eq!(format_elapsed(28_000), "28s");
        assert_eq!(format_elapsed(60_000), "1m");
        assert_eq!(format_elapsed(75_000), "1m 15s");
        assert_eq!(format_elapsed(3_600_000), "1h");
        assert_eq!(format_elapsed(3_720_000), "1h 2m");
    }
}
