use super::*;
use crate::ui::{Workspace, history::Load};
use plait_client::{
    agents::{CardLines, CardRead, CardReads},
    host::{ThreadSummary, agents::AgentList, harness::HarnessId},
};

#[derive(Default)]
pub(in crate::ui) struct Cards {
    epoch: u64,
    selection_generation: u64,
    entries: HashMap<String, CardEntry>,
}

/// The tab-opening intent owns this request, including while it is parked or queued.
#[derive(Clone)]
pub(in crate::ui) struct CardSelection {
    generation: u64,
    epoch: u64,
    machine: plait_client::machines::MachineId,
    agent: String,
}

#[derive(Default)]
struct CardEntry {
    reads: CardReads,
    harness: Option<HarnessId>,
    lines: CardLines,
}

impl CardEntry {
    fn refresh_lines(&mut self) {
        self.lines = self
            .reads
            .card
            .lines(self.harness.unwrap_or(HarnessId::Other));
    }
}

impl Plait {
    pub(in crate::ui) fn cancel_agent_reveal(&mut self) {
        self.agent_cards.selection_generation += 1;
        self.workspace.agents.reveal = None;
    }

    pub(in crate::ui) fn finish_card_selection(
        &mut self,
        selection: CardSelection,
        thread: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if selection.generation == self.agent_cards.selection_generation
            && selection.machine == self.machines.active
            && selection.epoch == self.host.connection.epoch
            && self.host.thread.selected.as_deref() == Some(thread)
        {
            self.workspace.agents.reveal = Some(selection.agent);
            self.resume_card_reveal(window, cx);
        }
    }

    pub(in crate::ui) fn resume_card_reveal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(agent) = self.workspace.agents.reveal.clone() else {
            return;
        };
        self.workspace.restore_pending[0] = false;
        if let Some(bookmark) = &mut self.workspace.restore {
            bookmark.conversation.before = None;
        }
        if self.tabs.lifecycle.hydrating {
            return;
        }
        if self.panel_fills() || self.workspace.tab != Workspace::Conversation {
            self.show_tab(Workspace::Conversation, window, cx);
        }
        if self.workspace.history.cache.detached {
            self.load_history(Load::Latest, window, cx);
        } else if !matches!(
            self.workspace.history.loading,
            Some(Load::Restore(Some(_)) | Load::Older)
        ) {
            self.reveal_agent(&agent, cx);
        }
    }

    fn agent_card_key(&self, id: &str) -> String {
        format!("{}/{}", self.machines.active.as_str(), id)
    }

    pub(in crate::ui) fn card_is_open(&self, id: &str) -> bool {
        self.host.connection.has_thread_agents()
            && self.agent_cards.epoch == self.host.connection.epoch
            && self
                .agent_cards
                .entries
                .get(id)
                .is_some_and(|e| e.reads.card.is_open())
    }

    pub(in crate::ui) fn set_agent_card(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        if !self.host.connection.has_thread_agents() || open == self.card_is_open(id) {
            return;
        }
        let key = self.agent_card_key(id);
        let mut prefs = self.preferences.value.clone();
        if open {
            prefs.agent_list_open.insert(key);
        } else {
            prefs.agent_list_open.remove(&key);
        }
        self.set_preferences(prefs, super::super::jump::PreferenceGroup::View, cx);
        if !open && let Some(entry) = self.agent_cards.entries.get_mut(id) {
            entry.reads.close();
            entry.refresh_lines();
            self.remeasure_agent_card(id);
        }
        self.sync_agent_cards(cx);
    }

    pub(in crate::ui) fn sync_agent_cards(&mut self, cx: &mut Context<Self>) {
        let epoch = self.host.connection.epoch;
        if self.agent_cards.epoch != epoch {
            self.agent_cards = Cards {
                epoch,
                ..Default::default()
            };
        }
        if !self.host.connection.has_thread_agents()
            || self.preferences.value.agent_list_open.is_empty()
        {
            return;
        }
        let prefix = format!("{}/", self.machines.active.as_str());
        let open = self
            .preferences
            .value
            .agent_list_open
            .iter()
            .filter_map(|key| key.strip_prefix(&prefix).map(str::to_owned))
            .collect::<Vec<_>>();
        for id in open {
            let Some(index) = self.thread_index(&id) else {
                continue;
            };
            let thread = &self.host.connection.threads()[index];
            let Some(summary) = thread.agents else {
                continue;
            };
            let run = self
                .host
                .thread
                .selected
                .as_ref()
                .filter(|selected| *selected == &id)
                .and_then(|_| self.latest_loaded_run())
                .map(str::to_owned);
            let entry = self.agent_cards.entries.entry(id.clone()).or_default();
            let before = entry.reads.card.generation();
            let read = entry
                .reads
                .observe(summary.revision, thread.status.busy(), run.as_deref());
            if before != entry.reads.card.generation() || entry.harness != thread.harness {
                entry.harness = thread.harness;
                entry.refresh_lines();
                self.remeasure_agent_card(&id);
            }
            if let Some(read) = read {
                self.fetch_agent_card(id, epoch, read, cx);
            }
        }
    }

    fn fetch_agent_card(&self, id: String, epoch: u64, read: CardRead, cx: &mut Context<Self>) {
        let client = self.host_client();
        let thread = id.clone();
        let watch = self.host.thread.watch_epoch;
        let task = cx
            .background_executor()
            .spawn(async move { client.thread_agents(thread, AgentList::Latest) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this.accepts_card(&id, epoch, read) {
                    return;
                }
                match result {
                    Ok(reply) => {
                        let entry = this.agent_cards.entries.get_mut(&id).unwrap();
                        let Some(read) = entry.reads.apply(read, &reply) else {
                            return;
                        };
                        entry.refresh_lines();
                        for key in entry.reads.needs_detail() {
                            this.fetch_card_detail(id.clone(), key, epoch, read, cx);
                        }
                        if this.agent_store().is_some_and(|s| s.snapshot_truncated)
                            && this.host.fill_missing_agents(epoch, watch, &id, reply)
                        {
                            let previous = this.workspace.history.display.clone();
                            this.reconcile_live_list(previous.as_deref());
                        }
                        this.remeasure_agent_card(&id);
                    }
                    Err(error) => {
                        this.notice = Some(error.to_string());
                        this.agent_cards
                            .entries
                            .get_mut(&id)
                            .unwrap()
                            .reads
                            .failed(read);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn accepts_card(&self, id: &str, epoch: u64, read: CardRead) -> bool {
        self.host.connection.epoch == epoch
            && self.card_is_open(id)
            && self
                .agent_cards
                .entries
                .get(id)
                .is_some_and(|e| e.reads.accepts(read))
    }

    fn fetch_card_detail(
        &self,
        id: String,
        key: String,
        epoch: u64,
        read: CardRead,
        cx: &mut Context<Self>,
    ) {
        let client = self.host_client();
        let thread = id.clone();
        let agent = key.clone();
        let task = cx
            .background_executor()
            .spawn(async move { client.thread_agent(thread, agent) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if matches!(&result, Err(plait_client::host::Error::Rejected(error)) if error.code == "not_found") {
                    if this.host.connection.epoch == epoch && let Some(entry) = this.agent_cards.entries.get_mut(&id) {
                        entry.reads.detail_not_found(read, &key);
                    }
                    return;
                }
                if !this.accepts_card(&id, epoch, read) {
                    return;
                }
                match result {
                    Ok(detail) if detail.agent.id == key => {
                        let entry = this.agent_cards.entries.get_mut(&id).unwrap();
                        entry.reads.detail(read, &key, &detail);
                        entry.refresh_lines();
                    }
                    Ok(_) => this.notice = Some("Host returned a different agent.".into()),
                    Err(error) => this.notice = Some(error.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn card_agent_lines(
        &self,
        thread: &ThreadSummary,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let lines = &self.agent_cards.entries[&thread.id].lines;
        if lines.lines.is_empty() && lines.more_label.is_none() {
            return None;
        }
        let tint = hint_on(if self.host.thread.selected.as_ref() == Some(&thread.id) {
            colors().selected
        } else {
            colors().rail
        });
        let mut body = column()
            .pl(px(15.))
            .text_size(px(11.))
            .text_color(rgb(tint));
        for line in &lines.lines {
            let key = line.id.clone();
            let tip = line.accessible.clone();
            let thread = thread.id.clone();
            body = body.child(
                button(
                    (
                        ElementId::from("card-agent"),
                        SharedString::from(key.clone()),
                    ),
                    "",
                )
                .w_full()
                .min_w_0()
                .h(px(18.))
                .font_weight(FontWeight::NORMAL)
                .pr_0()
                .pl(px(16. * line.depth as f32))
                .gap_1()
                .text_size(px(11.))
                .text_color(rgb(tint))
                .aria_label(line.accessible.clone())
                .tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.clone())).into())
                .child(mark(line.mark, tint))
                .when_some(line.harness.and_then(harness_logo), |el, logo| {
                    el.child(logo.size(px(11.)).text_color(rgb(tint)))
                })
                .children(line.name.clone())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .when(line.kind == AgentKind::Command, |el| el.font_family(mono()))
                        .child(line.task.clone()),
                )
                .when_some(line.state_word, |el, word| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(if line.mark == AgentMark::Failed {
                                colors().red
                            } else {
                                tint
                            }))
                            .child(word),
                    )
                })
                .on_activate(cx, move |this, window, cx| {
                    cx.stop_propagation();
                    this.cancel_agent_reveal();
                    let selection = CardSelection {
                        generation: this.agent_cards.selection_generation,
                        epoch: this.host.connection.epoch,
                        machine: this.machines.active.clone(),
                        agent: key.clone(),
                    };
                    this.open_host_thread(thread.clone(), Some(selection), window, cx);
                }),
            );
        }
        Some(
            body.children(
                lines
                    .more_label
                    .clone()
                    .map(|label| a11y_text("agent-more", label)),
            )
            .into_any_element(),
        )
    }
}
