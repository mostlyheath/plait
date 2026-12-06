use super::*;

pub(super) struct Menu {
    run: String,
    site: &'static str,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    selected: usize,
    scroll: ScrollHandle,
}

impl Plait {
    pub(in crate::ui) fn agent_list_control(
        &self,
        site: &'static str,
        run: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = run.to_owned();
        let menu = self
            .workspace
            .agents
            .menu
            .as_ref()
            .filter(|m| m.site == site && m.run == run);
        let mut trigger = button((ElementId::from(site), SharedString::from(key.clone())), "")
            .aria_label(label.to_owned())
            .aria_expanded(menu.is_some())
            .h(px(if site == "turn-agents" {
                crate::ui::live_conversation::CLOSING_LINE
            } else {
                20.
            }))
            .px_1()
            .gap_1()
            .text_color(rgb(colors().muted));
        if site == "header-agents" {
            trigger = trigger
                .rounded_full()
                .bg(rgba((colors().blue << 8) | 36))
                .when(self.host.connection.connected, |el| {
                    el.child(running_mark(px(13.)))
                })
                .when(!self.host.connection.connected, |el| {
                    el.child(dot(colors().blue))
                });
        }
        let trigger = trigger
            .child(label.to_owned())
            .on_activate(cx, move |this, window, cx| {
                if this.workspace.agents.menu.is_some() {
                    this.close_agent_menu(window, cx);
                } else {
                    this.open_agent_menu(site, &key, window, cx);
                }
            });
        div()
            .relative()
            .child(trigger)
            .when_some(menu, |el, menu| {
                el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(if site == "header-agents" { 20. } else { 0. }))
                        .child(self.agent_menu(menu, cx)),
                )
            })
            .into_any_element()
    }

    pub(in crate::ui) fn open_agent_menu(
        &mut self,
        site: &'static str,
        run: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        self.workspace.agents.menu = Some(Menu {
            site,
            run: run.into(),
            selected: 0,
            scroll: Default::default(),
            previous: window.focused(cx),
            focus: focus.clone(),
        });
        window.focus(&focus, cx);
        cx.notify();
    }

    fn close_agent_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.workspace.agents.menu.take().and_then(|m| m.previous) {
            window.focus(&handle, cx);
        }
        cx.notify();
    }

    fn agent_menu(&self, menu: &Menu, cx: &mut Context<Self>) -> AnyElement {
        let Some(store) = self.agent_store() else {
            return div().into_any_element();
        };
        let order = agents::order_run(store.agents(), &menu.run);
        let mut rows = column()
            .id("agent-menu-rows")
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll);
        for (index, placed) in order.iter().enumerate() {
            let Some(agent) = store.get(&placed.id) else {
                continue;
            };
            let key = placed.id.clone();
            rows = rows.child(
                agent_control(
                    "agent-menu-item",
                    AgentRow::new(agent, self.thread_harness()),
                    placed.depth,
                    self.preferences.value.shown().counts_and_hints,
                    if index == menu.selected {
                        colors().selected
                    } else {
                        colors().raised
                    },
                )
                .role(Role::MenuItem)
                .tab_stop(false)
                .when(index == menu.selected, |el| {
                    el.bg(rgb(colors().selected)).aria_active_descendant()
                })
                .on_activate(cx, move |this, window, cx| {
                    this.close_agent_menu(window, cx);
                    this.show_agent(&key, window, cx);
                }),
            );
        }
        let panel = column()
            .id("agent-menu")
            .role(Role::Menu)
            .aria_label("Agents")
            .audited()
            .track_focus(&menu.focus)
            .w(px(360.))
            .p_1()
            .border_1()
            .border_color(rgb(colors().edge))
            .rounded(px(SURFACE_CORNER))
            .bg(rgb(colors().raised))
            .shadow(floating_shadow())
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_agent_menu(window, cx)))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let Some(menu) = this.workspace.agents.menu.as_mut() else {
                    return;
                };
                match event.keystroke.key.as_str() {
                    "up" => {
                        menu.selected = menu.selected.saturating_sub(1);
                        menu.scroll.scroll_to_item(menu.selected);
                    }
                    "down" => {
                        menu.selected = (menu.selected + 1).min(order.len().saturating_sub(1));
                        menu.scroll.scroll_to_item(menu.selected);
                    }
                    "escape" => this.close_agent_menu(window, cx),
                    "enter" | "space" => {
                        let agent = order.get(menu.selected);
                        this.close_agent_menu(window, cx);
                        if let Some(agent) = agent {
                            this.show_agent(&agent.id, window, cx);
                        }
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(rows);
        deferred(
            anchored()
                .anchor(if menu.site == "header-agents" {
                    Anchor::TopLeft
                } else {
                    Anchor::BottomLeft
                })
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        )
        .into_any_element()
    }
}
