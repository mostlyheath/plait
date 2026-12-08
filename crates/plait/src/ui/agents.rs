//! Agent rows share the same marks and wording across the conversation and lists.
mod cards;
mod menu;
pub(super) mod panel;
mod presentation;
pub(super) use cards::{CardSelection, Cards};
use presentation::{AgentView, DisplayAgent};

use super::{Plait, theme::*, thread_controls::TextTooltip};
use gpui::{prelude::*, *};
use plait_client::{
    agents::{self, AgentDetails, AgentMark, AgentRow, AgentStore, OpenDetail},
    host::{MessageRole, agents::AgentKind},
};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Conversation {
    pub(super) menu: Option<menu::Menu>,
    view: Option<Box<AgentView>>,
    details: AgentDetails,
    panel: panel::PanelList,
    pub(super) reveal: Option<String>,
}

impl Conversation {
    pub(super) fn pause_reads(&mut self) {
        self.details.pause();
    }

    pub(super) fn pause(&mut self) {
        self.pause_reads();
        self.menu = None;
    }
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
    row: &DisplayAgent,
    depth: usize,
    counts: bool,
    surface: u32,
    panel_mark: Option<bool>,
) -> Control {
    let tip = row.accessible.clone();
    let tint = hint_on(surface);
    button((ElementId::from(site), row.id.clone()), "")
        .w_full()
        .min_w_0()
        .h(px(26.))
        .px_1()
        .pl(px(4. + 16. * depth as f32))
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::NORMAL)
        .aria_label(row.accessible.clone())
        .tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.to_string())).into())
        .child(match panel_mark {
            Some(spinning) => div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(13.))
                .flex_shrink_0()
                .child(if spinning {
                    running_mark(px(13.)).into_any_element()
                } else {
                    mark(row.mark, tint).into_any_element()
                })
                .into_any_element(),
            None => mark(row.mark, tint).into_any_element(),
        })
        .when_some(row.harness.and_then(harness_logo), |el, logo| {
            el.child(logo.size(px(13.)).flex_shrink_0().text_color(rgb(tint)))
        })
        .when_some(row.name.clone(), |el, name| {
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
                .child(row.task.clone()),
        )
        .when_some(row.doing.clone(), |el, doing| {
            el.child(
                div()
                    .max_w(relative(0.4))
                    .truncate()
                    .font_family(mono())
                    .text_color(rgb(tint))
                    .child(doing),
            )
        })
        .when_some(row.state_word, |el, word| {
            el.child(
                div()
                    .text_color(rgb(if row.mark == AgentMark::Failed {
                        text_on(colors().red, surface)
                    } else {
                        tint
                    }))
                    .child(word),
            )
        })
        .when_some(row.elapsed.clone(), |el, time| {
            el.child(div().font_family(mono()).text_color(rgb(tint)).child(time))
        })
        .when(counts, |el| {
            el.children([&row.steps, &row.tokens].into_iter().flatten().map(|text| {
                div()
                    .flex_shrink_0()
                    .font_features(tabular_nums())
                    .text_color(rgb(tint))
                    .child(text.clone())
            }))
        })
}

impl Plait {
    fn agent_store(&self) -> Option<&AgentStore> {
        self.host.connection.has_thread_agents().then_some(())?;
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
        self.workspace.agents.view.as_ref()?.current.as_deref()
    }

    pub(super) fn header_agent_run(&self) -> Option<&str> {
        let view = self.workspace.agents.view.as_ref()?;
        view.current
            .as_deref()
            .filter(|run| self.agent_words(run).is_some())
            .or(view.background.as_deref())
            .or(view.last_running.as_deref())
            .or(view.current.as_deref())
    }

    pub(super) fn has_agent_view(&self) -> bool {
        self.workspace.agents.view.is_some()
    }

    pub(super) fn background_spinner(&self, run: &str) -> bool {
        self.host.connection.connected
            && self
                .conversation_snapshot()
                .is_some_and(|s| s.status != plait_client::host::ThreadStatus::Running)
            && self
                .workspace
                .agents
                .view
                .as_ref()
                .and_then(|v| v.background.as_deref())
                == Some(run)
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
                .child(if self.background_spinner(run) {
                    running_mark(px(13.)).into_any_element()
                } else {
                    dot(colors().blue).into_any_element()
                })
                .child(self.agent_list_control("background-agents", run, label, colors().muted, cx))
                .into_any_element(),
        )
    }

    pub(super) fn agent_words(&self, run: &str) -> Option<&str> {
        let view = self.workspace.agents.view.as_ref()?;
        let store = self.agent_store()?;
        let words = view.runs.get(run)?;
        let incomplete = store.summary.map_or(store.snapshot_truncated, |s| {
            s.running > view.running
                || s.commands > view.commands
                || store.snapshot_truncated
                    && (s.running, s.commands) != (view.running, view.commands)
        });
        if incomplete {
            words.bounded.as_deref()
        } else {
            words.exact.as_deref()
        }
    }

    pub(super) fn agent_call(&self, id: &str, depth: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self
            .workspace
            .agents
            .view
            .as_ref()
            .and_then(|v| v.rows.get(id))
        else {
            return div().into_any_element();
        };
        let detail = self.workspace.agents.details.disclosure(id);
        let key = row.id.clone();
        column()
            .w_full()
            .min_w_0()
            .child(
                agent_control(
                    "agent-call",
                    row,
                    depth,
                    self.preferences.value.shown().counts_and_hints,
                    colors().bg,
                    None,
                )
                .aria_expanded(detail.is_some())
                .on_activate(cx, move |this, _, cx| this.toggle_agent_detail(&key, cx)),
            )
            .when_some(detail, |el, d| {
                el.child(self.detail_body(&row.id, d, false, cx))
            })
            .into_any_element()
    }

    fn detail_body(
        &self,
        id: &SharedString,
        detail: &OpenDetail,
        panel: bool,
        cx: &Context<Self>,
    ) -> Audited<Stateful<Div>> {
        let mut body = column()
            .id((
                ElementId::from(if panel {
                    "panel-agent-detail"
                } else {
                    "agent-detail"
                }),
                id.clone(),
            ))
            .role(Role::Group)
            .aria_label("Agent detail")
            .audited()
            .pl(px(if panel { 24. } else { 16. }))
            .gap_1()
            .text_size(px(12.))
            .text_color(rgb(colors().muted));
        let Some(reply) = &detail.text else {
            return body.child(a11y_text(
                "status",
                detail
                    .error
                    .as_ref()
                    .map(SharedString::from)
                    .unwrap_or_else(|| "Loading…".into()),
            ));
        };
        if let Some(command) = &reply.command {
            return body
                .font_family(mono())
                .child(a11y_text("command", command.clone()))
                .children(detail.error.clone().map(|s| a11y_text("error", s)));
        }
        body = body.children(reply.prompt.clone().map(|s| a11y_text("prompt", s)));
        let skip = reply.steps.len().saturating_sub(5);
        if !panel && let Some(label) = reply.earlier.clone() {
            let key = id.clone();
            body = body.child(
                button((ElementId::from("agent-steps"), key.clone()), label)
                    .aria_expanded(detail.earlier)
                    .on_activate(cx, move |this, _, cx| {
                        this.workspace.agents.details.toggle_steps(&key);
                        this.remeasure_agent(&key);
                        cx.notify();
                    }),
            );
        }
        let mut steps = column()
            .id("steps")
            .role(Role::List)
            .aria_label("Steps")
            .audited()
            .when(panel, |el| el.ml(px(-17.)).pr(px(4.)));
        let mark_position = panel.then(|| self.panel_running_mark()).flatten();
        for (index, step) in reply
            .steps
            .iter()
            .enumerate()
            .skip(if panel || detail.earlier { 0 } else { skip })
        {
            steps = steps.child(
                row()
                    .w_full()
                    .min_w_0()
                    .id(("agent-step", index))
                    .role(Role::ListItem)
                    .aria_label(step.label.clone())
                    .audited()
                    .h(px(26.))
                    .gap_1()
                    .when(panel, |el| {
                        el.child(div().w(px(13.)).flex_shrink_0().when(
                            mark_position == Some(panel::RunningMark::Step(index)),
                            |slot| slot.child(running_mark(px(13.))),
                        ))
                    })
                    .child(SharedString::from(&step.name))
                    .when_some(step.target.clone(), |el, t| {
                        el.child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .font_family(mono())
                                .truncate()
                                .child(SharedString::from(t)),
                        )
                    })
                    .when(panel && step.target.is_none(), |el| {
                        el.child(div().flex_1())
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(hint_on(if panel {
                                colors().rail
                            } else {
                                colors().bg
                            })))
                            .child(step.status),
                    ),
            );
        }
        body.when(!reply.steps.is_empty(), |el| el.child(steps))
            .children(detail.error.clone().map(|s| a11y_text("error", s)))
            .children(reply.ending.clone().map(|s| a11y_text("ending", s)))
    }

    fn remeasure_agent(&self, id: &str) {
        if let Some(&i) = self.workspace.live_layout.row_of_agent.get(id) {
            self.workspace.live_scroll.remeasure_items(i..i + 1);
        }
    }

    pub(super) fn toggle_agent_detail(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.workspace.agents.details.close(id) {
            self.workspace.agents.details.open_disclosure(id);
            if self.workspace.agents.details.needs_read(id) {
                self.read_agent_detail(id, cx);
            }
        }
        self.remeasure_agent(id);
        cx.notify();
    }

    pub(super) fn refresh_agent_details(&mut self, cx: &mut Context<Self>) {
        if self.overview.is_some() || !self.host.connection.connected {
            return;
        }
        let Some(store) = self.agent_store() else {
            return;
        };
        for id in self.workspace.agents.details.changed(store) {
            if self.agents_panel_visible()
                || self.workspace.agents.details.disclosure(&id).is_some()
            {
                self.read_agent_detail(&id, cx);
            }
        }
    }

    fn read_agent_detail(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.host.connection.connected {
            return;
        }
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
                if !this.host.connection.has_thread_agents()
                    || !this.host.accepts_watch(epoch, watch, &thread)
                {
                    return;
                }
                if !this.workspace.agents.details.complete(&key, serial, result) {
                    return;
                }
                this.refresh_agent_details(cx);
                this.remeasure_agent(&key);
                cx.notify();
            });
        })
        .detach();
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
        if self.workspace.agents.details.disclosure(id).is_none() {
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
