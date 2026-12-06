//! Add independently measured agent rows to the existing turn and work folds.
use super::*;
use crate::agents::{AgentStore, ConversationPlacement, PlacedAgent};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentGroup {
    pub key: String,
    pub count: usize,
}

struct Projection<'a> {
    snapshot: &'a Snapshot,
    store: &'a AgentStore,
    placement: ConversationPlacement,
    old: Vec<DisplayRow>,
    raw: Vec<usize>,
    boundaries: Vec<usize>,
}

impl Layout {
    pub fn place_agents(&mut self, snapshot: &Snapshot, store: &AgentStore) {
        if store.is_empty() {
            return;
        }
        let mut projection = Projection {
            snapshot,
            store,
            placement: store.placement(),
            old: std::mem::take(&mut self.rows),
            raw: std::mem::take(&mut self.raw_index_of_row),
            boundaries: Vec::with_capacity(self.slots.len() + 1),
        };
        let mut start = 0;
        let mut run = None;
        for i in 0..projection.old.len() {
            let next = match &projection.old[i] {
                DisplayRow::FoldedTurn { id, .. } => Some(id),
                DisplayRow::Slot(Slot::Message(m))
                    if snapshot.messages[*m].role == MessageRole::User =>
                {
                    self.turn_of_message.get(&snapshot.messages[*m].id)
                }
                _ => None,
            };
            if let Some(next) = next.cloned().filter(|next| Some(next) != run.as_ref()) {
                projection.turn(self, start..i, run.as_deref());
                start = i;
                run = Some(next);
            }
        }
        projection.turn(self, start..projection.old.len(), run.as_deref());
        projection.boundaries.push(self.rows.len());
        for row in self
            .row_of_tool
            .values_mut()
            .chain(self.row_of_message.values_mut())
        {
            *row = projection.boundaries[*row];
        }
        for fold in Arc::make_mut(&mut self.work) {
            // Unbound agents may be the only work between a request and its reply.
            fold.rows = projection.boundaries[fold.rows.start - 1] + 1
                ..projection.boundaries[fold.rows.end];
        }
    }

    fn plan_agent_group(&mut self, work: &[(usize, bool)], snapshot: &Snapshot, run: Option<&str>) {
        self.agent_work.extend(work.iter().map(|(row, _)| *row));
        let earlier = work.len().saturating_sub(crate::tool_view::VISIBLE_CALLS);
        let mut hidden = work[..earlier]
            .iter()
            .filter(|(_, running)| !running)
            .peekable();
        let Some(&&(first, _)) = hidden.peek() else {
            return;
        };
        // The original tool group stays open when its first agent ends.
        // Which row carries the disclosure can change independently.
        let first_tool = work
            .iter()
            .find_map(|&(row, _)| match self.slots[self.raw_index(row)] {
                Slot::Tool(i) => Some(snapshot.tools[i].id.clone()),
                _ => None,
            });
        let Some(key) = first_tool.or_else(|| run.map(|id| format!("agent-work:{id}"))) else {
            return;
        };
        self.agent_groups.insert(
            first,
            AgentGroup {
                key: key.clone(),
                count: hidden.clone().count(),
            },
        );
        self.agent_folded
            .extend(hidden.map(|(row, _)| (*row, key.clone())));
    }
}

impl Projection<'_> {
    fn turn(&mut self, layout: &mut Layout, range: Range<usize>, run: Option<&str>) {
        if range.is_empty() {
            return;
        }
        let last = range.end - 1;
        let folded = matches!(self.old[last], DisplayRow::FoldedTurn { .. });
        let trailing = run
            .filter(|_| !folded)
            .map_or(&[][..], |id| self.placement.for_run_end(id));
        let before_reply = matches!(self.old[last], DisplayRow::Slot(Slot::Streaming))
            || matches!(self.old[last],DisplayRow::Slot(Slot::Message(i)) if self.snapshot.messages[i].role == MessageRole::Assistant);
        let mut work = Vec::new();
        let mut has_agents = !trailing.is_empty();
        for i in range {
            if i == last && before_reply {
                self.push_agents(layout, trailing, i, None, &mut work);
            }
            self.boundaries.push(layout.rows.len());
            let slot = match self.old[i] {
                DisplayRow::Slot(Slot::Tool(tool)) => Some(tool),
                _ => None,
            };
            let at_call = slot.map_or(&[][..], |t| {
                self.placement.for_call(&self.snapshot.tools[t].id)
            });
            if at_call.is_empty() {
                if slot.is_some() {
                    work.push((layout.rows.len(), false));
                }
                layout.rows.push(self.old[i].clone());
                layout.raw_index_of_row.push(self.raw[i]);
            } else {
                has_agents = true;
                self.push_agents(layout, at_call, i, slot.map(Slot::Tool), &mut work);
            }
        }
        if !before_reply {
            self.push_agents(layout, trailing, last, None, &mut work);
        }
        if has_agents {
            layout.plan_agent_group(&work, self.snapshot, run);
        }
        if let Some(id) = run.filter(|run| self.store.for_run(run).any(|a| a.state.is_running())) {
            layout
                .agent_turn_ends
                .insert(layout.rows.len() - 1, id.to_owned());
        }
    }

    fn push_agents(
        &self,
        layout: &mut Layout,
        agents: &[PlacedAgent],
        i: usize,
        slot: Option<Slot>,
        work: &mut Vec<(usize, bool)>,
    ) {
        for (index, agent) in agents.iter().enumerate() {
            let row = layout.rows.len();
            work.push((
                row,
                self.store
                    .get(&agent.id)
                    .is_some_and(|a| a.state.is_running()),
            ));
            layout.row_of_agent.insert(agent.id.clone(), row);
            layout.raw_index_of_row.push(self.raw[i]);
            layout.rows.push(DisplayRow::Agent {
                agent: agent.clone(),
                closing_slot: slot.filter(|_| index + 1 == agents.len()),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        agents::tests::agent,
        host::{Message, Tool, agents::AgentState},
    };

    fn layout(snapshot: &Snapshot, store: &AgentStore) -> Layout {
        let mut layout = build_layout(
            snapshot,
            true,
            &[],
            &Default::default(),
            None,
            false,
            &Default::default(),
        );
        layout.place_agents(snapshot, store);
        layout
    }

    #[test]
    fn late_agents_replace_only_loaded_calls_and_running_rows_stay_unfolded() {
        let snapshot = Snapshot {
            messages: vec![
                Message {
                    id: "request".into(),
                    role: MessageRole::User,
                    text: "Inspect the redraw path".into(),
                    ..Default::default()
                },
                Message {
                    id: "answer".into(),
                    role: MessageRole::Assistant,
                    text: "Done".into(),
                    ..Default::default()
                },
            ],
            tools: (0..8)
                .map(|i| Tool {
                    id: i.to_string(),
                    name: "Agent".into(),
                    status: ToolStatus::Running,
                    input: "{}".into(),
                    output: String::new(),
                    after: Some(Some("request".into())),
                })
                .collect(),
            ..Default::default()
        };
        let mut store = AgentStore::default();
        let before = layout(&snapshot, &store);
        let mut parent = agent("parent", "request", AgentState::Running);
        parent.call = Some("0".into());
        let mut child = agent("child", "request", AgentState::Completed);
        child.parent = Some("parent".into());
        let mut absent = agent("absent", "request", AgentState::Running);
        absent.call = Some("not-loaded".into());
        let trailing = agent("tail", "request", AgentState::Stopped);
        store.apply(vec![child, parent.clone(), absent, trailing], false);
        let live = layout(&snapshot, &store);
        assert_eq!(live.row_of_agent["parent"], before.row_of_tool["0"]);
        assert_eq!(live.row_of_agent["child"], live.row_of_agent["parent"] + 1);
        assert!(
            matches!(&live.rows[live.row_of_agent["child"]], DisplayRow::Agent{agent,..} if agent.depth == 1)
        );
        assert_eq!(live.row_of_agent["tail"] + 1, live.row_of_message["answer"]);
        assert!(!live.row_of_agent.contains_key("absent"));
        assert!(!live.agent_folded.contains_key(&live.row_of_agent["parent"]));
        assert!(live.agent_folded.contains_key(&live.row_of_agent["child"]));
        parent.state = AgentState::Completed;
        store.merge(vec![parent]);
        let ended = layout(&snapshot, &store);
        assert_eq!(ended.rows, live.rows);
        assert_eq!(live.agent_groups.values().next().unwrap().key, "0");
        assert_eq!(ended.agent_groups.values().next().unwrap().key, "0");
        assert!(
            ended
                .agent_folded
                .contains_key(&ended.row_of_agent["parent"])
        );
        assert!(matches!(
            diff_layout(
                Some((&snapshot, &before.rows)),
                Some((&snapshot, &ended.rows))
            ),
            Update::Patch { .. }
        ));
    }
}
