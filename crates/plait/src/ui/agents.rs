//! Agent rows share the same marks and wording across the conversation and lists.
mod cards;
mod menu;
pub(super) use cards::Cards;

use super::{Plait, theme::*, thread_controls::TextTooltip};
use gpui::{prelude::*, *};
use plait_client::{
    agents::{self, AgentDetails, AgentMark, AgentRow, AgentStore, OpenDetail},
    host::{MessageRole, agents::AgentKind},
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Conversation {
    menu: Option<menu::Menu>,
    details: AgentDetails,
    pub(super) reveal: Option<String>,
}

#[cfg(all(test, debug_assertions))]
impl Conversation {
    pub(super) fn detail_loaded(&self, id: &str) -> bool {
        self.details.get(id).is_some_and(|d| d.reply.is_some())
    }
}

fn mark(state: AgentMark, hint: u32) -> Div {
    match state {
        AgentMark::Running => dot(colors().blue),
        AgentMark::Failed => dot(colors().red),
        AgentMark::Ended => div()
            .size(px(7.))
            .rounded_full()
            .border_1()
            .border_color(rgb(hint)),
    }
    .flex_shrink_0()
}

fn agent_control(
    site: &'static str,
    row: AgentRow,
    depth: usize,
    counts: bool,
    surface: u32,
) -> Control {
    let tip = row.accessible.clone();
    let tint = hint_on(surface);
    button((ElementId::from(site), SharedString::from(row.id)), "")
        .w_full()
        .min_w_0()
        .h(px(26.))
        .px_1()
        .pl(px(4. + 16. * depth as f32))
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL)
        .aria_label(row.accessible)
        .tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.clone())).into())
        .child(mark(row.mark, tint))
        .when_some(row.harness.and_then(harness_logo), |el, logo| {
            el.child(logo.size(px(13.)).flex_shrink_0().text_color(rgb(tint)))
        })
        .when_some(row.name, |el, name| {
            el.child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(colors().text))
                    .truncate()
                    .child(name),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(row.kind == AgentKind::Command, |el| el.font_family(mono()))
                .child(row.task),
        )
        .when_some(row.doing.as_ref(), |el, doing| {
            el.child(
                div()
                    .max_w(relative(0.4))
                    .truncate()
                    .font_family(mono())
                    .text_color(rgb(tint))
                    .child(doing.text()),
            )
        })
        .when_some(row.state_word, |el, word| {
            el.child(
                div()
                    .text_color(rgb(if row.mark == AgentMark::Failed {
                        colors().red
                    } else {
                        tint
                    }))
                    .child(word),
            )
        })
        .when_some(row.elapsed, |el, time| {
            el.child(div().font_family(mono()).text_color(rgb(tint)).child(time))
        })
        .when(counts, |el| {
            el.children(row.steps.map(agents::format_steps))
                .children(row.tokens.map(agents::format_tokens))
        })
}

impl Plait {
    fn agent_store(&self) -> Option<&AgentStore> {
        self.host.connection.has_thread_agents.then_some(())?;
        self.host
            .connection
            .agents(self.host.thread.selected.as_deref()?)
    }

    fn latest_loaded_run(&self) -> Option<&str> {
        let snapshot = self.host.thread.snapshot.as_ref()?;
        let message = snapshot
            .messages
            .iter()
            .rev()
            .find(|m| m.role == MessageRole::User)?;
        Some(
            self.workspace
                .live_layout
                .turn_of_message
                .get(&message.id)
                .unwrap_or(&message.id),
        )
    }

    pub(super) fn current_agent_run(&self) -> Option<&str> {
        let store = self.agent_store().filter(|s| !s.is_empty())?;
        let run = self.latest_loaded_run()?;
        store.for_run(run).next().map(|agent| agent.run.as_str())
    }

    pub(super) fn background_agent_line(
        &self,
        run: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let label = self.agent_words(run)?;
        Some(
            row()
                .w_full()
                .max_w(px(CONTENT_WIDTH))
                .mx_auto()
                .gap_1()
                .when(self.host.connection.connected, |el| {
                    el.child(running_mark(px(13.)))
                })
                .child(self.agent_list_control("background-agents", run, &label, cx))
                .into_any_element(),
        )
    }

    pub(super) fn agent_words(&self, run: &str) -> Option<String> {
        let store = self.agent_store()?;
        // Thread totals may span turns. A larger total can include an agent
        // the host counted without retaining a row.
        let incomplete = store.summary.is_some_and(|s| {
            s.running.saturating_add(s.commands)
                > store
                    .agents()
                    .iter()
                    .filter(|a| a.state.is_running())
                    .count() as u64
        });
        agents::state_line_words(
            store.for_run(run),
            None,
            u64::from(incomplete || store.snapshot_truncated || store.history_truncated),
        )
    }

    pub(super) fn agent_call(&self, id: &str, depth: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(agent) = self.agent_store().and_then(|s| s.get(id)) else {
            return div().into_any_element();
        };
        let row = AgentRow::new(agent, self.thread_harness());
        let detail = self.workspace.agents.details.get(id);
        let key = id.to_owned();
        column()
            .child(
                agent_control(
                    "agent-call",
                    row,
                    depth,
                    self.preferences.value.shown().counts_and_hints,
                    colors().bg,
                )
                .aria_expanded(detail.is_some())
                .on_activate(cx, move |this, _, cx| this.toggle_agent_detail(&key, cx)),
            )
            .when_some(detail, |el, d| el.child(self.detail_body(id, d, cx)))
            .into_any_element()
    }

    fn detail_body(&self, id: &str, detail: &OpenDetail, cx: &Context<Self>) -> Div {
        let mut body = column()
            .pl(px(16.))
            .gap_1()
            .text_size(px(12.))
            .text_color(rgb(colors().muted));
        let Some(reply) = &detail.reply else {
            return body.child(detail.error.clone().unwrap_or_else(|| "Loading…".into()));
        };
        let escape = plait_client::display_text::escape;
        if reply.agent.kind == AgentKind::Command {
            return body.font_family(mono()).child(escape(&reply.agent.task));
        }
        body = body.children(reply.prompt.as_deref().map(escape));
        let skip = reply.steps.len().saturating_sub(5);
        if skip > 0 {
            let key = id.to_owned();
            let label = format!("{skip} earlier step{}", if skip == 1 { "" } else { "s" });
            body = body.child(
                button(
                    (
                        ElementId::from("agent-steps"),
                        SharedString::from(key.clone()),
                    ),
                    label,
                )
                .aria_expanded(detail.earlier)
                .on_activate(cx, move |this, _, cx| {
                    this.workspace.agents.details.toggle_steps(&key);
                    this.remeasure_agent(&key);
                    cx.notify();
                }),
            );
        }
        for (index, step) in
            reply
                .steps
                .iter()
                .enumerate()
                .skip(if detail.earlier { 0 } else { skip })
        {
            body = body.child(
                row()
                    .id((
                        ElementId::from("agent-step"),
                        SharedString::from(format!("{id}-{index}")),
                    ))
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{} {}, {}",
                        escape(&step.name),
                        step.target.as_deref().map(escape).unwrap_or_default(),
                        step.status.label()
                    ))
                    .audited()
                    .h(px(26.))
                    .gap_1()
                    .child(escape(&step.name))
                    .when_some(step.target.as_deref(), |el, t| {
                        el.child(div().font_family(mono()).truncate().child(escape(t)))
                    })
                    .child(
                        div()
                            .text_color(rgb(hint_on(colors().bg)))
                            .child(step.status.label()),
                    ),
            );
        }
        body.children(detail.error.clone()).children(
            reply
                .result
                .as_deref()
                .or(reply.agent.note.as_deref())
                .map(escape),
        )
    }

    fn remeasure_agent(&self, id: &str) {
        if let Some(&i) = self.workspace.live_layout.row_of_agent.get(id) {
            self.workspace.live_scroll.remeasure_items(i..i + 1);
        }
    }

    fn toggle_agent_detail(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.workspace.agents.details.close(id) {
            self.read_agent_detail(id, cx);
        }
        self.remeasure_agent(id);
        cx.notify();
    }

    pub(super) fn refresh_agent_details(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.agent_store() else {
            return;
        };
        for id in self.workspace.agents.details.changed(store) {
            self.read_agent_detail(&id, cx);
        }
    }

    fn read_agent_detail(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(thread) = self.host.thread.selected.clone() else {
            return;
        };
        let epoch = self.host.connection.epoch;
        let watch = self.host.thread.watch_epoch;
        let client = self.host_client();
        let key = id.to_owned();
        let Some(agent) = self.agent_store().and_then(|s| s.get(id)).cloned() else {
            return;
        };
        let serial = self.workspace.agents.details.begin(&agent);
        let task = cx.background_executor().spawn({
            let thread = thread.clone();
            let key = key.clone();
            async move { client.thread_agent(thread, key) }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this.host.accepts_watch(epoch, watch, &thread) {
                    return;
                }
                if !this.workspace.agents.details.complete(
                    &key,
                    serial,
                    result.map_err(|e| e.to_string()),
                ) {
                    return;
                }
                this.refresh_agent_details(cx);
                this.remeasure_agent(&key);
                cx.notify();
            });
        })
        .detach();
    }

    fn show_agent(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel_fills() || self.workspace.tab != super::Workspace::Conversation {
            self.show_tab(super::Workspace::Conversation, window, cx);
        }
        self.reveal_agent(id, cx);
    }

    pub(super) fn reveal_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(agent) = self.agent_store().and_then(|s| s.get(id)) else {
            return;
        };
        let run = agent.run.clone();
        if self.workspace.live_layout.folded_row_index(&run).is_some() {
            self.open_folded_turn(&run, cx);
        }
        let Some(&index) = self.workspace.live_layout.row_of_agent.get(id) else {
            return;
        };
        if self.work_open_at(index) == Some(false) {
            self.toggle_finished_work(&run, cx);
        }
        if let Some(key) = self.workspace.live_layout.agent_folded.get(&index).cloned()
            && !self.group_open(&key)
        {
            self.toggle_tool_group(&key, cx);
        }
        if self.workspace.agents.details.get(id).is_none() {
            self.toggle_agent_detail(id, cx);
        }
        self.workspace.live_scroll.scroll_to(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
        self.workspace.agents.reveal = None;
        cx.notify();
    }
}
