use super::*;
use plait_client::{
    agents::{CardRead, CardReads},
    host::{ThreadSummary, agents::AgentList, harness::HarnessId},
};

#[derive(Default)]
pub(in crate::ui) struct Cards {
    epoch: u64,
    entries: HashMap<String, CardReads>,
}

impl Plait {
    fn agent_card_key(&self, id: &str) -> String {
        format!("{}/{}", self.machines.active.as_str(), id)
    }

    pub(in crate::ui) fn card_is_open(&self, id: &str) -> bool {
        self.host.connection.has_thread_agents
            && self.agent_cards.epoch == self.host.connection.epoch
            && self
                .agent_cards
                .entries
                .get(id)
                .is_some_and(|e| e.card.is_open())
    }

    pub(in crate::ui) fn set_agent_card(&mut self, id: &str, open: bool, cx: &mut Context<Self>) {
        if !self.host.connection.has_thread_agents || open == self.card_is_open(id) {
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
            entry.close();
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
        if !self.host.connection.has_thread_agents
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
            let before = entry.card.generation();
            if let Some(read) =
                entry.observe(summary.revision, thread.status.busy(), run.as_deref())
            {
                if before != entry.card.generation() {
                    self.remeasure_agent_card(&id);
                }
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
                        let Some(read) = entry.apply(read, &reply) else {
                            return;
                        };
                        for key in entry.card.needs_detail() {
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
                        this.agent_cards.entries.get_mut(&id).unwrap().failed(read);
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
                .is_some_and(|e| e.accepts(read))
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
                if !this.accepts_card(&id, epoch, read) {
                    return;
                }
                match result {
                    Ok(detail) if detail.agent.id == key => this
                        .agent_cards
                        .entries
                        .get_mut(&id)
                        .unwrap()
                        .detail(read, &key, &detail),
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
        if !self.card_is_open(&thread.id) {
            return None;
        }
        let lines = self.agent_cards.entries[&thread.id]
            .card
            .lines(thread.harness.unwrap_or(HarnessId::Other));
        let tint = hint_on(if self.host.thread.selected.as_ref() == Some(&thread.id) {
            colors().selected
        } else {
            colors().rail
        });
        let mut body = column()
            .pl(px(15.))
            .text_size(px(11.))
            .text_color(rgb(tint));
        for line in lines.lines {
            let key = line.id;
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
                .tooltip(move |_, cx| cx.new(|_| TextTooltip(line.accessible.clone())).into())
                .child(mark(line.mark, tint))
                .when_some(line.harness.and_then(harness_logo), |el, logo| {
                    el.child(logo.size(px(11.)).text_color(rgb(tint)))
                })
                .children(line.name)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .when(line.kind == AgentKind::Command, |el| el.font_family(mono()))
                        .child(line.task),
                )
                .on_activate(cx, move |this, window, cx| {
                    cx.stop_propagation();
                    this.select_host_thread(thread.clone(), window, cx);
                    if this.host.thread.selected.as_ref() == Some(&thread) {
                        this.workspace.agents.reveal = Some(key.clone());
                        this.show_agent(&key, window, cx);
                    }
                }),
            );
        }
        Some(body.children(lines.more_label).into_any_element())
    }
}
