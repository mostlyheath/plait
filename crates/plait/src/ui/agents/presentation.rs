use super::*;
use plait_client::host::harness::HarnessId;

pub(super) struct AgentView {
    stamp: (u64, u64, HarnessId),
    pub(super) current: Option<String>,
    pub(super) background: Option<String>,
    pub(super) last_running: Option<String>,
    pub(super) panel_order: std::rc::Rc<[agents::PlacedAgent]>,
    pub(super) rows: HashMap<String, DisplayAgent>,
    pub(super) runs: HashMap<String, RunView>,
    pub(super) running: u64,
    pub(super) commands: u64,
}

pub(super) struct RunView {
    pub(super) order: std::ops::Range<usize>,
    pub(super) exact: Option<String>,
    pub(super) bounded: Option<String>,
}

// GPUI owns these shared strings across frames, including in activation and tooltip closures.
pub(super) struct DisplayAgent {
    pub(super) id: SharedString,
    pub(super) kind: AgentKind,
    pub(super) mark: AgentMark,
    pub(super) harness: Option<HarnessId>,
    pub(super) name: Option<SharedString>,
    pub(super) task: SharedString,
    pub(super) state_word: Option<&'static str>,
    pub(super) elapsed: Option<SharedString>,
    pub(super) accessible: SharedString,
    pub(super) doing: Option<SharedString>,
    pub(super) steps: Option<SharedString>,
    pub(super) tokens: Option<SharedString>,
}

impl From<AgentRow> for DisplayAgent {
    fn from(row: AgentRow) -> Self {
        Self {
            id: row.id.into(),
            kind: row.kind,
            mark: row.mark,
            harness: row.harness,
            name: row.name.map(Into::into),
            task: row.task.into(),
            state_word: row.state_word,
            elapsed: row.elapsed.map(Into::into),
            accessible: row.accessible.into(),
            doing: row.doing.map(|d| d.text().into()),
            steps: row.steps.map(|n| agents::format_steps(n).into()),
            tokens: row.tokens.map(|n| agents::format_tokens(n).into()),
        }
    }
}

impl AgentView {
    fn new(store: &AgentStore, stamp: (u64, u64, HarnessId)) -> Self {
        let mut view = Self {
            stamp,
            current: None,
            background: None,
            last_running: None,
            runs: HashMap::new(),
            panel_order: Default::default(),
            rows: HashMap::with_capacity(store.len()),
            running: 0,
            commands: 0,
        };
        for agent in store.agents() {
            view.rows
                .insert(agent.id.clone(), AgentRow::new(agent, stamp.2).into());
            if agent.state.is_running() {
                view.last_running = Some(agent.run.clone());
                if agent.counts_as_agent() {
                    view.running += 1
                } else {
                    view.commands += 1
                }
            }
        }
        let mut panel_order = Vec::with_capacity(store.len());
        for (run, rows) in store.runs_newest_first() {
            let start = panel_order.len();
            panel_order.extend(agents::order_agent_refs(&rows));
            view.runs.insert(
                run.to_owned(),
                RunView {
                    order: start..panel_order.len(),
                    exact: agents::state_line_words(rows.iter().copied(), None, 0),
                    bounded: agents::state_line_words(rows, None, 1),
                },
            );
        }
        view.panel_order = panel_order.into();
        view
    }
}

impl Plait {
    pub(in crate::ui) fn rebuild_agent_view(&mut self) {
        let Some(store) = self.agent_store().filter(|s| !s.is_empty()) else {
            self.workspace.agents.view = None;
            return;
        };
        let thread = self.host.thread.selected.as_deref().unwrap();
        let stamp = (
            self.host.connection.epoch,
            self.host.connection.agent_read_stamp(thread),
            self.thread_harness(),
        );
        if self
            .workspace
            .agents
            .view
            .as_ref()
            .is_none_or(|v| v.stamp != stamp)
        {
            self.workspace.agents.view = Some(Box::new(AgentView::new(store, stamp)));
        }
        let current = self.latest_loaded_run().map(str::to_owned);
        let busy = self
            .conversation_snapshot()
            .is_some_and(|s| s.status.busy());
        let view = self.workspace.agents.view.as_mut().unwrap();
        view.current = current.filter(|r| view.runs.contains_key(r));
        view.background = self
            .workspace
            .live_layout
            .agent_turn_ends
            .iter()
            .filter(|(_, run)| !busy || Some(run.as_str()) != view.current.as_deref())
            .max_by_key(|(row, _)| *row)
            .map(|(_, run)| run.clone());
    }
}
