use super::*;
use crate::ui::{BackTab, Tab};

pub(in crate::ui) struct Menu {
    run: String,
    site: &'static str,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
    trigger: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    _blur: Subscription,
    selected: usize,
    scroll: ScrollHandle,
}

impl Plait {
    pub(in crate::ui) fn agent_list_control(
        &self,
        site: &'static str,
        run: &str,
        label: &str,
        tint: u32,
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
            .aria_label(
                if matches!(label, "Finished" | "Failed" | "Stopped" | "Interrupted") {
                    format!("{label}, show agents")
                } else {
                    label.to_owned()
                },
            )
            .aria_expanded(menu.is_some())
            .h(px(if site == "turn-agents" {
                crate::ui::live_conversation::CLOSING_LINE
            } else {
                20.
            }))
            .border_0()
            .px_0()
            .font_features(tabular_nums())
            .font_weight(
                if matches!(label, "Finished" | "Failed" | "Stopped" | "Interrupted") {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                },
            )
            .gap_1()
            .text_color(rgb(tint));
        if site == "header-agents" {
            trigger = trigger
                .px(px(6.))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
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
            .when(menu.is_some(), |el| {
                el.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            })
            .child(label.to_owned())
            .on_activate(cx, move |this, window, cx| {
                if this
                    .workspace
                    .agents
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.run == key && menu.site == site)
                {
                    this.close_agent_menu(window, cx);
                } else {
                    this.open_agent_menu(site, &key, window, cx);
                }
            });
        div()
            .relative()
            .child(trigger)
            .when_some(menu, |el, menu| {
                let trigger = menu.trigger.clone();
                el.on_children_prepainted(move |children, _, _| {
                    trigger.set(children.first().copied())
                })
                .child(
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
        let blur = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            if let Some(menu) = this.workspace.agents.menu.take()
                && (menu.focus.is_focused(window) || window.focused(cx).is_none())
            {
                window.focus(&this.focus, cx);
            }
            cx.notify();
        });
        self.workspace.agents.menu = Some(Menu {
            trigger: Default::default(),
            _blur: blur,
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

    pub(in crate::ui) fn close_agent_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.workspace.agents.menu.take()
            && (menu.focus.is_focused(window) || menu.focus.contains_focused(window, cx))
        {
            window.focus(
                menu.previous
                    .as_ref()
                    .filter(|h| h.is_rendered(window))
                    .unwrap_or(&self.focus),
                cx,
            );
        }
        cx.notify();
    }

    pub(in crate::ui) fn dismiss_unfocused_agent_menu(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &self.workspace.agents.menu else {
            return;
        };
        if !menu.focus.is_focused(window) && !menu.focus.contains_focused(window, cx) {
            self.workspace.agents.menu = None;
            return;
        }
        // Virtualized triggers and their runs can disappear during this draw.
        let focus = menu.focus.clone();
        cx.defer_in(window, move |this, window, cx| {
            if this
                .workspace
                .agents
                .menu
                .as_ref()
                .is_some_and(|m| m.focus == focus)
                && !focus.is_rendered(window)
            {
                this.workspace.agents.menu = None;
                if focus.is_focused(window) {
                    window.focus(&this.focus, cx);
                }
                cx.notify();
            }
        });
    }

    fn tab_from_agent_menu(&mut self, back: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close_agent_menu(window, cx);
        if back {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
        }
    }

    fn agent_menu(&self, menu: &Menu, cx: &mut Context<Self>) -> AnyElement {
        let Some(view) = &self.workspace.agents.view else {
            return div().into_any_element();
        };
        let Some(run) = view.runs.get(&menu.run) else {
            return div().into_any_element();
        };
        let rows_of_thread = view.panel_order.clone();
        let range = run.order.clone();
        let order = &rows_of_thread[range.clone()];
        let mut rows = column()
            .id("agent-menu-rows")
            .max_h(px(320.))
            .overflow_y_scroll()
            .track_scroll(&menu.scroll);
        for (index, placed) in order.iter().enumerate() {
            let Some(agent) = view.rows.get(&placed.id) else {
                continue;
            };
            let key = agent.id.clone();
            rows = rows.child(
                agent_control(
                    "agent-menu-item",
                    agent,
                    placed.depth,
                    self.preferences.value.shown().counts_and_hints,
                    if index == menu.selected {
                        colors().selected
                    } else {
                        colors().raised
                    },
                    None,
                )
                .role(Role::MenuItem)
                .tab_stop(false)
                .when(index == menu.selected, |el| {
                    el.bg(rgb(colors().selected)).aria_active_descendant()
                })
                .on_activate(cx, move |this, window, cx| {
                    this.close_agent_menu(window, cx);
                    this.open_agents(Some(&key), window, cx);
                }),
            );
        }
        let trigger = menu.trigger.clone();
        let panel =
            column()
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
                .on_mouse_down_out(
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if !trigger
                            .get()
                            .is_some_and(|bounds| bounds.contains(&event.position))
                        {
                            this.close_agent_menu(window, cx)
                        }
                    }),
                )
                .on_action(cx.listener(|this, _: &Tab, window, cx| {
                    this.tab_from_agent_menu(false, window, cx)
                }))
                .on_action(cx.listener(|this, _: &BackTab, window, cx| {
                    this.tab_from_agent_menu(true, window, cx)
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let Some(menu) = this.workspace.agents.menu.as_mut() else {
                        return;
                    };
                    let order = &rows_of_thread[range.clone()];
                    let modifiers = event.keystroke.modifiers;
                    match event.keystroke.key.as_str() {
                        "up" => {
                            menu.selected = menu.selected.saturating_sub(1);
                            menu.scroll.scroll_to_item(menu.selected);
                        }
                        "down" => {
                            menu.selected = (menu.selected + 1).min(order.len().saturating_sub(1));
                            menu.scroll.scroll_to_item(menu.selected);
                        }
                        "tab" if !modifiers.control && !modifiers.platform && !modifiers.alt => {
                            this.tab_from_agent_menu(modifiers.shift, window, cx)
                        }
                        "escape" => this.close_agent_menu(window, cx),
                        "enter" | "space" => {
                            let agent = order.get(menu.selected);
                            this.close_agent_menu(window, cx);
                            if let Some(agent) = agent {
                                this.open_agents(Some(&agent.id), window, cx);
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
