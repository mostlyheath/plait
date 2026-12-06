//! The full thread list shares its rows and detail reads with the conversation.
use super::*;
use plait_client::{
    host::agents::{AgentList, ThreadAgentsReply},
    panel::PanelKind,
    panes::PaneKind,
    tabs::TabTarget,
};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct PanelList {
    requested: Option<PageStamp>,
    pages: Option<Task<()>>,
    error: Option<String>,
    finished: bool,
    scroll: UniformListScrollHandle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PageStamp {
    connection: u64,
    watch: u64,
    revision: u64,
}

impl Plait {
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
        if let Some(id) = id {
            self.select_panel_agent(id, cx);
        }
    }

    fn select_panel_agent(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.agent_store().and_then(|store| store.get(id)).is_none() {
            return;
        }
        self.workspace.agents.details.select(Some(id));
        if self.workspace.agents.details.get(id).is_none() {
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
        if self.panel_kind() != Some(PanelKind::Agents) || !target {
            self.workspace.agents.details.select(None);
            if self.workspace.agents.panel.requested.is_some() {
                self.workspace.agents.panel = PanelList::default();
            }
            if self.panel_kind() == Some(PanelKind::Agents) {
                if let Some(panel) = self.tabs.model.panel_mut() {
                    panel.open_on(PanelKind::Changes);
                }
                if self.panel_focus[PaneKind::Agents as usize].contains_focused(window, cx) {
                    window.focus(&self.panel_focus[PaneKind::Changes as usize], cx);
                }
            }
            return;
        }
        let revision = self
            .agent_store()
            .and_then(|s| s.summary)
            .map_or(0, |s| s.revision);
        let stamp = PageStamp {
            connection: self.host.connection.epoch,
            watch: self.host.thread.watch_epoch,
            revision,
        };
        if self.workspace.agents.panel.requested != Some(stamp) {
            self.read_panel_agents(stamp, cx);
        }
        if self.workspace.agents.details.selected().is_none()
            && let Some(first) = self
                .workspace
                .agents
                .view
                .as_ref()
                .and_then(|v| v.panel_order.first())
        {
            let id = first.id.clone();
            self.select_panel_agent(&id, cx);
        }
    }

    fn read_panel_agents(&mut self, stamp: PageStamp, cx: &mut Context<Self>) {
        let Some(thread) = self.host.thread.selected.clone() else {
            return;
        };
        let issued = self.host.connection.agent_read_stamp(&thread);
        let client = self.host_client();
        let executor = cx.background_executor().clone();
        self.workspace.agents.panel.requested = Some(stamp);
        self.workspace.agents.panel.error = None;
        self.workspace.agents.panel.finished = false;
        // Dropping the task when the panel closes also stops further pages.
        self.workspace.agents.panel.pages = Some(cx.spawn(async move |this, cx| {
            let mut before = None;
            let mut cursors = HashSet::new();
            loop {
                let older = before.is_some();
                let request = AgentList::Page {
                    limit: Some(100),
                    before,
                };
                let (client, id) = (client.clone(), thread.clone());
                let result = executor
                    .spawn(async move { client.thread_agents(id, request) })
                    .await;
                let next = this
                    .update(cx, |this, cx| {
                        if !this
                            .host
                            .accepts_watch(stamp.connection, stamp.watch, &thread)
                            || this.workspace.agents.panel.requested != Some(stamp)
                            || this.panel_kind() != Some(PanelKind::Agents)
                            || !this.has_agents_target()
                        {
                            return None;
                        }
                        let next = match result {
                            Ok(page) => {
                                this.apply_panel_page(stamp, &thread, issued, older, page, cx)
                            }
                            Err(error) => {
                                this.workspace.agents.panel.error = Some(error.to_string());
                                None
                            }
                        };
                        this.workspace.agents.panel.finished = next.is_none();
                        cx.notify();
                        if next
                            .as_ref()
                            .is_some_and(|cursor| !cursors.insert(cursor.clone()))
                        {
                            this.workspace.agents.panel.error =
                                Some("The host repeated an agent list page.".into());
                            return None;
                        }
                        next
                    })
                    .ok()
                    .flatten();
                if next.is_none() {
                    break;
                }
                before = next;
            }
        }));
    }

    fn apply_panel_page(
        &mut self,
        stamp: PageStamp,
        thread: &str,
        issued: u64,
        older: bool,
        mut page: ThreadAgentsReply,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let next = page.before.take();
        if !self.host.apply_agent_list_page(
            stamp.connection,
            stamp.watch,
            thread,
            issued,
            older,
            page,
        ) {
            self.workspace.agents.panel.error =
                Some("The agent list changed. Reopen Agents to reload it.".into());
            return None;
        }
        if self.workspace.history.display.is_some() {
            self.reconcile_live_folding();
        } else {
            self.rebuild_agent_view();
        }
        self.refresh_agent_details(cx);
        next
    }

    pub(super) fn panel_agent_running(&self, id: &str) -> bool {
        self.host.connection.connected
            && self
                .agent_store()
                .and_then(|s| s.get(id))
                .is_some_and(|a| a.state.is_running())
    }

    pub(in crate::ui) fn move_panel_agent(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.modifiers.modified() {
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
        if let Some(row) = view.panel_order.get(next) {
            let id = row.id.clone();
            // Virtualization can remove the old focused row during this scroll.
            window.focus(&self.panel_focus[PaneKind::Agents as usize], cx);
            self.select_panel_agent(&id, cx);
        }
        cx.stop_propagation();
    }

    fn panel_agent_row(&self, placed: &agents::PlacedAgent, cx: &Context<Self>) -> Control {
        let agent = &self.workspace.agents.view.as_ref().unwrap().rows[&placed.id];
        let details = &self.workspace.agents.details;
        let selected = details.selected() == Some(&placed.id);
        let heading_mark = selected
            && self.panel_agent_running(&placed.id)
            && (agent.kind == AgentKind::Command
                || details
                    .get(&placed.id)
                    .and_then(|d| d.text.as_ref())
                    .and_then(|t| t.running_step)
                    .is_none());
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
        .tab_stop(selected)
        .when(selected, |el| {
            el.bg(rgb(colors().selected)).text_color(rgb(colors().text))
        })
        .on_activate(cx, move |this, _, cx| this.select_panel_agent(&key, cx))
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
                    .audited()
                    .h(px((count as f32 * 26.).min(260.)))
                    .max_h(relative(0.5))
                    .child(
                        uniform_list(
                            "panel-agent-rows",
                            count,
                            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                let Some(view) = &this.workspace.agents.view else {
                                    return Vec::new();
                                };
                                range
                                    .filter_map(|i| view.panel_order.get(i))
                                    .map(|p| this.panel_agent_row(p, cx))
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(&agents.panel.scroll)
                        .size_full(),
                    ),
            );
        } else if agents.panel.error.is_none() {
            body = body.child(a11y_text(
                "agent-list-status",
                if agents.panel.finished {
                    "No agent details were recorded."
                } else {
                    "Loading agents…"
                },
            ));
        }
        if let Some(id) = agents.details.selected()
            && let Some(detail) = agents.details.get(id)
        {
            body = body.child(
                column()
                    .id((
                        ElementId::from("panel-agent-content"),
                        SharedString::from(id.to_owned()),
                    ))
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(self.detail_body(id, detail, true, cx)),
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
