//! The full thread list shares its rows and detail reads with the conversation.
use super::*;
use plait_client::{
    host::agents::AgentList, host_state::AgentPagePosition, panel::PanelKind, panes::PaneKind,
    tabs::TabTarget,
};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct PanelList {
    watch: Option<PageStamp>,
    before: Option<String>,
    newer: Option<String>,
    // The last fully paged head is the stopping point for the next refresh.
    head: Option<String>,
    stop_at: Option<String>,
    cursors: HashSet<String>,
    newest_revision: u64,
    dropped: u64,
    pages: Option<Task<()>>,
    error: Option<String>,
    finished: bool,
    scroll: UniformListScrollHandle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PageStamp {
    connection: u64,
    watch: u64,
}

impl PanelList {
    fn advance(&mut self, next: Option<String>) {
        self.before = next.filter(|cursor| {
            if self.cursors.insert(cursor.clone()) {
                true
            } else {
                self.error = Some("The host repeated an agent list page.".into());
                false
            }
        });
        self.finished = self.before.is_none();
        if self.finished {
            self.cursors.clear();
        }
    }
}

impl Plait {
    pub(in crate::ui) fn panel_entry_focus(&self) -> &FocusHandle {
        let kind = self.panel_focus_kind();
        if kind == PaneKind::Agents && self.workspace.agents.view.is_some() {
            &self.agent_list_focus
        } else {
            &self.panel_focus[kind as usize]
        }
    }

    pub(in crate::ui) fn has_agents_target(&self) -> bool {
        let Some(store) = self.agent_store() else {
            return false;
        };
        let active = self
            .tabs
            .model
            .active()
            .and_then(|id| self.tabs.model.get(id));
        matches!(active.map(|t| t.session().target()), Some(TabTarget::Existing { id, .. }) if Some(id) == self.host.thread.selected.as_ref())
            && (store.summary.is_some() || !store.is_empty())
    }

    pub(in crate::ui) fn open_agents(
        &mut self,
        id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_agents_target() {
            return;
        }
        self.show_panel(Some(PanelKind::Agents), window, cx);
        if self.agents_panel_visible()
            && let Some(id) = id
        {
            self.select_panel_agent(id, cx);
        }
    }

    fn select_panel_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.agent_store().and_then(|store| store.get(id)).is_none() {
            return;
        }
        self.workspace.agents.details.select(Some(id));
        if self.workspace.agents.details.needs_read(id) {
            self.read_agent_detail(id, cx);
        }
        if let Some(index) = self
            .workspace
            .agents
            .view
            .as_ref()
            .and_then(|v| v.panel_order.iter().position(|p| p.id == id))
        {
            self.workspace
                .agents
                .panel
                .scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    pub(in crate::ui) fn sync_agents_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.has_agents_target();
        self.sync_agents_palette(target, window, cx);
        if window.is_window_active() {
            crate::ui::actions::set_agents_menu(cx, target);
        }
        if !self.agents_panel_visible() || !target {
            self.workspace.agents.details.select(None);
            let panel = &mut self.workspace.agents.panel;
            panel.pages = None;
            if panel.error.take().is_some() {
                *panel = PanelList::default();
            }
            if self.agents_panel_visible() && !target && self.agents_target_absent() {
                let focused =
                    self.panel_focus[PaneKind::Agents as usize].contains_focused(window, cx);
                if let Some(panel) = self.tabs.model.panel_mut() {
                    panel.open_on(PanelKind::Changes);
                }
                self.sync_panel_scope(self.panel_recorded(), window, cx);
                self.load_workspace_locations(cx);
                if focused {
                    window.focus(&self.panel_focus[PaneKind::Changes as usize], cx);
                }
                cx.notify();
            }
            return;
        }
        if self.host.connection.connected {
            let stamp = PageStamp {
                connection: self.host.connection.epoch,
                watch: self.host.thread.watch_epoch,
            };
            let store = self.agent_store().unwrap();
            let revision = store.summary.map_or(0, |s| s.revision);
            let missed = store.missed_by_watch
                || self
                    .workspace
                    .agents
                    .view
                    .as_ref()
                    .is_some_and(|v| v.runs.values().any(|run| run.order.len() >= 64));
            let panel = &mut self.workspace.agents.panel;
            if panel.watch != Some(stamp) {
                *panel = PanelList {
                    watch: Some(stamp),
                    ..Default::default()
                };
            }
            if panel.pages.is_none()
                && panel.error.is_none()
                && (!panel.finished || missed && revision > panel.newest_revision)
            {
                self.read_panel_page(stamp, cx);
            }
        } else {
            self.workspace.agents.panel.pages = None;
        }
        let agents = &self.workspace.agents;
        if !agents.details.selected().is_some_and(|id| {
            agents
                .view
                .as_ref()
                .is_some_and(|v| v.rows.contains_key(id))
        }) {
            if let Some(first) = agents.view.as_ref().and_then(|v| v.panel_order.first()) {
                let id = first.id.clone();
                self.select_panel_agent(&id, cx);
                if self.panel_focus[PaneKind::Agents as usize].is_focused(window) {
                    window.focus(&self.agent_list_focus, cx);
                }
            } else {
                self.workspace.agents.details.select(None);
            }
        }
    }

    fn agents_target_absent(&self) -> bool {
        let host = &self.host.connection;
        if !host.connected || host.connecting {
            return false;
        }
        if !host.has_thread_agents() {
            return true;
        }
        self.tabs
            .model
            .active()
            .and_then(|id| self.tabs.model.get(id))
            .is_some_and(|tab| match tab.session().target() {
                TabTarget::Existing { id, .. } => {
                    host.thread_known_without_agents(id)
                        || self.navigation.error.is_some()
                            && self.host.thread.snapshot.as_ref().is_some_and(|s| {
                                s.id == *id && s.agents.is_empty() && !s.agents_truncated
                            })
                }
                _ => true,
            })
    }

    pub(super) fn agents_panel_visible(&self) -> bool {
        self.panel_is_open()
            && self.overview.is_none()
            && self.panel_kind() == Some(PanelKind::Agents)
    }

    fn read_panel_page(&mut self, stamp: PageStamp, cx: &mut Context<Self>) {
        let Some(thread) = self.host.thread.selected.clone() else {
            return;
        };
        let issued = self.host.connection.agent_read_stamp(&thread);
        let client = self.host_client();
        let panel = &mut self.workspace.agents.panel;
        let before = panel.before.clone();
        let newest = before.is_none();
        let request = AgentList::Page {
            limit: Some(100),
            before,
        };
        let task = cx.background_executor().spawn({
            let id = thread.clone();
            async move { client.thread_agents(id, request) }
        });
        panel.pages = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this
                    .host
                    .accepts_watch(stamp.connection, stamp.watch, &thread)
                    || this.workspace.agents.panel.watch != Some(stamp)
                {
                    return;
                }
                this.workspace.agents.panel.pages = None;
                if !this.agents_panel_visible() || !this.has_agents_target() {
                    return;
                }
                match result {
                    Ok(mut page) => {
                        let next = page.before.take();
                        let panel = &mut this.workspace.agents.panel;
                        if newest {
                            panel.stop_at = panel.head.take();
                            panel.head = page.agents.last().map(|a| a.id.clone());
                            panel.newer = None;
                        }
                        let meets_previous = panel
                            .stop_at
                            .as_ref()
                            .is_some_and(|id| page.agents.iter().any(|a| &a.id == id));
                        panel.dropped = panel.dropped.max(page.dropped);
                        let position = if newest {
                            AgentPagePosition::Newest
                        } else {
                            AgentPagePosition::Older {
                                newer: panel.newer.as_deref(),
                            }
                        };
                        let Some(applied) = this.host.apply_agent_list_page(
                            stamp.connection,
                            stamp.watch,
                            &thread,
                            issued,
                            position,
                            page,
                        ) else {
                            return;
                        };
                        if newest {
                            panel.newest_revision = applied.revision;
                        }
                        if applied.skipped {
                            // The next current read must also cover this hole.
                            panel.head = None;
                        }
                        if applied.first.is_some() {
                            panel.newer = applied.first;
                        }
                        panel.advance(if meets_previous { None } else { next });
                        if this.workspace.history.display.is_some() {
                            this.reconcile_live_folding();
                        } else {
                            this.rebuild_agent_view();
                        }
                        this.refresh_agent_details(cx);
                    }
                    Err(error) => {
                        let panel = &mut this.workspace.agents.panel;
                        panel.error = Some(error.to_string());
                        panel.finished = true;
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn panel_running_mark(&self) -> Option<RunningMark> {
        let id = self.workspace.agents.details.selected()?;
        let agent = self.agent_store()?.get(id)?;
        if !self.host.connection.connected || !agent.state.is_running() {
            return None;
        }
        let step = self
            .workspace
            .agents
            .details
            .get(id)
            .and_then(|d| d.text.as_ref())
            .and_then(|t| t.running_step);
        Some(match (agent.kind, step) {
            (AgentKind::Agent, Some(i)) => RunningMark::Step(i),
            _ => RunningMark::Heading,
        })
    }

    fn move_panel_agent(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.agent_list_focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        let down = match event.keystroke.key.as_str() {
            "down" => true,
            "up" => false,
            _ => return,
        };
        let agents = &self.workspace.agents;
        let Some(view) = &agents.view else { return };
        let Some(current) = view
            .panel_order
            .iter()
            .position(|p| Some(p.id.as_str()) == agents.details.selected())
        else {
            return;
        };
        let next = if down {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        if next != current
            && let Some(row) = view.panel_order.get(next)
        {
            let id = row.id.clone();
            self.select_panel_agent(&id, cx);
        }
        cx.stop_propagation();
    }

    pub(in crate::ui) fn agent_option_focus(
        &self,
    ) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut App) + use<> {
        let focus = self.agent_list_focus.clone();
        move |_, w, cx| w.focus(&focus, cx)
    }

    fn panel_agent_row(
        &self,
        placed: &agents::PlacedAgent,
        window: &Window,
        cx: &Context<Self>,
    ) -> Control {
        let agent = &self.workspace.agents.view.as_ref().unwrap().rows[&placed.id];
        let details = &self.workspace.agents.details;
        let selected = details.selected() == Some(&placed.id);
        let heading_mark = selected && self.panel_running_mark() == Some(RunningMark::Heading);
        let key = agent.id.clone();
        agent_control(
            "panel-agent-row",
            agent,
            placed.depth,
            self.preferences.value.shown().counts_and_hints,
            if selected {
                colors().selected
            } else {
                colors().rail
            },
            Some(heading_mark),
        )
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        .tab_stop(false)
        .when(selected && self.agent_list_focus.is_focused(window), |el| {
            el.aria_active_descendant()
        })
        .when(selected, |el| {
            el.bg(rgb(colors().selected)).text_color(rgb(colors().text))
        })
        .on_a11y_action(AccessibleAction::Focus, self.agent_option_focus())
        .on_mouse_down(MouseButton::Left, |_, w, _| w.prevent_default())
        .on_activate(cx, move |this, w, cx| {
            w.focus(&this.agent_list_focus, cx);
            this.select_panel_agent(&key, cx)
        })
    }

    pub(in crate::ui) fn agents_panel(&self, cx: &Context<Self>) -> AnyElement {
        let agents = &self.workspace.agents;
        let count = agents.view.as_ref().map_or(0, |v| v.panel_order.len());
        let mut body = column().p_2().gap_3().flex_1().min_h_0();
        if count > 0 {
            body = body.child(
                column()
                    .id("panel-agent-list")
                    .role(Role::ListBox)
                    .aria_label("Thread agents")
                    .track_focus(&self.agent_list_focus)
                    .on_key_down(cx.listener(Self::move_panel_agent))
                    .focus_visible(focused_control)
                    .audited()
                    // Leave the inset focus outline clear of opaque selected rows.
                    .p(px(1.5))
                    .h(px((count as f32 * 26.).min(260.) + 3.))
                    .max_h(relative(0.5))
                    .flex_shrink_0()
                    .child(
                        uniform_list(
                            "panel-agent-rows",
                            count,
                            cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                                let Some(view) = &this.workspace.agents.view else {
                                    return Vec::new();
                                };
                                range
                                    .filter_map(|i| view.panel_order.get(i))
                                    .map(|p| this.panel_agent_row(p, window, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .when_some(
                            agents.details.selected().and_then(|id| {
                                let view = agents.view.as_ref()?;
                                let row = view.rows.get(id)?;
                                Some(OffscreenSelection {
                                    focus: self.agent_list_focus.clone(),
                                    order: view.panel_order.clone(),
                                    id: row.id.clone(),
                                    label: row.accessible.clone(),
                                })
                            }),
                            |list, selection| list.with_decoration(selection),
                        )
                        .track_scroll(&agents.panel.scroll)
                        .size_full(),
                    ),
            );
        }
        if count == 0 && agents.panel.error.is_none() {
            body = body.child(a11y_text(
                "agent-list-status",
                if agents.panel.finished {
                    "No agent details were recorded."
                } else if !self.host.connection.connected && !self.host.connection.connecting {
                    "Disconnected"
                } else if !self.has_agents_target()
                    && let Some(error) = &self.navigation.error
                {
                    error.as_str()
                } else {
                    "Loading agents…"
                }
                .to_owned(),
            ));
        }
        if agents.panel.dropped > 0 {
            body = body.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(hint_on(colors().rail)))
                    .child(a11y_text(
                        "agent-list-dropped",
                        format!("{} more", agents.panel.dropped),
                    )),
            );
        }
        if let Some(id) = agents.details.selected()
            && let Some(row) = agents.view.as_ref().and_then(|v| v.rows.get(id))
            && let Some(detail) = agents.details.get(id)
        {
            body = body.child(
                column()
                    .id((ElementId::from("panel-agent-content"), row.id.clone()))
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.detail_body(&row.id, detail, true, cx)),
            );
        }
        body.children(
            agents
                .panel
                .error
                .clone()
                .map(|e| a11y_text("agent-list-error", e)),
        )
        .into_any_element()
    }
}

// Virtualization removes offscreen option nodes. Keep the accessible selection
// under the focused list even when the person scrolls past its painted row.
struct OffscreenSelection {
    focus: FocusHandle,
    order: std::rc::Rc<[agents::PlacedAgent]>,
    id: SharedString,
    label: SharedString,
}

impl UniformListDecoration for OffscreenSelection {
    fn compute(
        &self,
        visible: std::ops::Range<usize>,
        _: Bounds<Pixels>,
        _: Point<Pixels>,
        _: Pixels,
        _: usize,
        window: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        if self
            .order
            .get(visible)
            .is_some_and(|rows| rows.iter().any(|p| p.id == self.id.as_ref()))
        {
            return div().into_any_element();
        }
        let option = div()
            .size(px(0.))
            .id((ElementId::from("panel-agent-row"), self.id.clone()))
            .role(Role::ListBoxOption)
            .aria_label(self.label.clone())
            .aria_selected(true)
            .audited();
        if self.focus.is_focused(window) {
            option.aria_active_descendant()
        } else {
            let focus = self.focus.clone();
            option.on_a11y_action(AccessibleAction::Focus, move |_, w, cx| w.focus(&focus, cx))
        }
        .into_any_element()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::ui) enum RunningMark {
    Heading,
    Step(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn repeated_cursor_finishes_the_page_sequence() {
        let mut panel = PanelList::default();
        panel.advance(Some("older".into()));
        assert!(!panel.finished);
        panel.advance(Some("older".into()));
        assert!(panel.finished && panel.before.is_none() && panel.error.is_some());
    }
}
