//! The other saved machines' projects and threads in the sidebar. What they
//! list comes from the links (`machine_links`), matched to the window's own
//! projects in `plait_client::elsewhere`. A card here is not live: it shows
//! what its machine last listed, and activating it moves the window there.

use super::{
    Plait,
    navigation::{anchored_row_menu, card_detail_line, card_mark, now_ms, title},
    session::UNTITLED,
    theme::*,
    thread_controls::TextTooltip,
};
use gpui::{prelude::*, *};
use plait_client::{machines::MachineId, navigation as nav};

/// The machines a project is also on, after its name: the machine glyph and
/// their names, in hint text.
pub(super) fn machines_note(names: String) -> Div {
    row()
        .flex_shrink_0()
        .max_w(px(112.))
        .gap(px(3.))
        .text_size(px(11.))
        .text_color(rgb(colors().subtle))
        .child(icon("machine").size(px(11.)).flex_shrink_0())
        .child(div().min_w_0().truncate().child(names))
}

/// The menu of a card for a thread on another machine.
fn card_menu_id(machine: &MachineId, thread: &str) -> String {
    format!("elsewhere:{}:{thread}", machine.as_str())
}

/// Up to this many saved machines, the filter is a row of segments; beyond
/// it, a button that opens a menu.
const FILTER_SEGMENTS: usize = 3;

/// The overview shows this many threads that wait on other machines, and
/// says how many more there are.
const OVERVIEW_WAITING: usize = 6;

/// The menu the filter opens when there are too many machines for segments.
const FILTER_MENU: &str = "machine-filter";

impl Plait {
    /// The one machine the sidebar lists, when the person chose one and the
    /// choice still stands.
    pub(super) fn listed_machine(&self) -> Option<&plait_client::machines::Machine> {
        let preferences = &self.preferences.value;
        preferences
            .machines
            .listed(preferences.listed_machine.as_ref())
    }

    /// Lists one machine in the sidebar, or every machine. It moves the
    /// window nowhere; the choice is this device's.
    pub(super) fn list_machine(&mut self, machine: Option<MachineId>, cx: &mut Context<Self>) {
        if self.preferences.value.listed_machine == machine {
            return;
        }
        let mut value = self.preferences.value.clone();
        value.listed_machine = machine;
        self.set_preferences(value, super::jump::PreferenceGroup::View, cx);
        self.navigation.invalidate_rows();
        cx.notify();
    }

    /// The row above the projects that chooses whose work is listed: `All`
    /// or one machine. With one saved machine there is nothing to choose.
    pub(super) fn machine_filter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let saved = self.preferences.value.machines.list();
        if saved.len() < 2 {
            return None;
        }
        let listed = self.listed_machine().map(|machine| machine.id.clone());
        let filter = if saved.len() <= FILTER_SEGMENTS {
            self.filter_segments(listed, cx)
        } else {
            self.filter_button(listed, cx)
        };
        Some(div().px_2().pt_2().child(filter).into_any_element())
    }

    /// One choice of the filter, as a radio button.
    fn filter_choice(
        &self,
        id: impl Into<ElementId>,
        label: String,
        spoken: String,
        machine: Option<MachineId>,
        chosen: bool,
        cx: &mut Context<Self>,
    ) -> Control {
        let tone = if chosen { Tone::Selected } else { Tone::Ghost };
        toned_button(id, label, tone)
            .role(Role::RadioButton)
            .aria_toggled(if chosen {
                Toggled::True
            } else {
                Toggled::False
            })
            .aria_label(spoken)
            .on_activate(cx, move |this, window, cx| {
                if this.navigation.menu.as_deref() == Some(FILTER_MENU) {
                    this.dismiss_row_menu(window, cx);
                }
                this.list_machine(machine.clone(), cx);
            })
    }

    fn filter_segments(&self, listed: Option<MachineId>, cx: &mut Context<Self>) -> AnyElement {
        let saved = self.preferences.value.machines.list();
        let segment = |choice: Control| {
            choice
                .h(px(22.))
                .flex_1()
                .min_w_0()
                .justify_center()
                .rounded(px(ITEM_CORNER))
        };
        let mut choices = segmented()
            .id("machine-filter")
            .w_full()
            .role(Role::RadioGroup)
            .aria_label("Machines listed")
            .audited()
            .child(segment(self.filter_choice(
                "machine-filter-all",
                "All".into(),
                "List every machine".into(),
                None,
                listed.is_none(),
                cx,
            )));
        for (index, machine) in saved.iter().enumerate() {
            choices = choices.child(segment(self.filter_choice(
                ("machine-filter-one", index),
                machine.name.clone(),
                format!("List {} only", machine.name),
                Some(machine.id.clone()),
                listed.as_ref() == Some(&machine.id),
                cx,
            )));
        }
        choices.into_any_element()
    }

    fn filter_button(&self, listed: Option<MachineId>, cx: &mut Context<Self>) -> AnyElement {
        let saved = self.preferences.value.machines.list();
        let current = self
            .listed_machine()
            .map_or_else(|| "All machines".to_owned(), |machine| machine.name.clone());
        let open = self.navigation.menu.as_deref() == Some(FILTER_MENU);
        let trigger = toned_button("machine-filter", "", Tone::Filled)
            .w_full()
            .h(px(26.))
            .px(px(9.))
            .gap(px(6.))
            .aria_label(format!("Machines listed: {current}"))
            .child(icon("machine").size(px(12.)).flex_shrink_0())
            .child(title(current))
            .child(icon("down").size(px(9.)).flex_shrink_0())
            .on_activate(cx, |this, window, cx| {
                this.open_row_menu(FILTER_MENU.into(), window, cx);
                cx.stop_propagation();
            });
        let menu = open.then(|| {
            let mut panel = self
                .row_menu_panel(FILTER_MENU.into(), false, cx)
                .gap(px(2.))
                .child(
                    self.filter_choice(
                        "machine-filter-all",
                        "All machines".into(),
                        "List every machine".into(),
                        None,
                        listed.is_none(),
                        cx,
                    )
                    .justify_start()
                    .when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                        el.track_focus(focus)
                    }),
                );
            for (index, machine) in saved.iter().enumerate() {
                panel = panel.child(
                    self.filter_choice(
                        ("machine-filter-one", index),
                        machine.name.clone(),
                        format!("List {} only", machine.name),
                        Some(machine.id.clone()),
                        listed.as_ref() == Some(&machine.id),
                        cx,
                    )
                    .justify_start(),
                );
            }
            div()
                .absolute()
                .top(px(28.))
                .right_0()
                .child(anchored_row_menu(panel))
        });
        div()
            .relative()
            .child(trigger)
            .children(menu)
            .into_any_element()
    }

    /// What waits for the person on the other listed machines, above the
    /// overview's own cards. `None` when nothing does.
    pub(super) fn overview_elsewhere(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let waiting = self.needs_elsewhere();
        if waiting.is_empty() {
            return None;
        }
        let found = self.elsewhere();
        let count = waiting.len();
        let more = count.saturating_sub(OVERVIEW_WAITING);
        let amber = colors().amber;
        Some(
            column()
                .flex_shrink_0()
                .px(px(16.))
                .pt_3()
                .gap(px(8.))
                .child(
                    row()
                        .gap_2()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(12.))
                                .text_color(rgb(colors().muted))
                                .child(a11y_text("overview-elsewhere-title", "On other machines")),
                        )
                        .child(
                            tag(
                                "overview-elsewhere-count",
                                format!(
                                    "{count} {}",
                                    if count == 1 { "needs you" } else { "need you" }
                                ),
                                amber,
                            )
                            .rounded_full()
                            .bg(rgba((amber << 8) | 0x24))
                            .px(px(7.))
                            .py(px(2.)),
                        ),
                )
                .child(
                    row().flex_wrap().items_stretch().gap(px(10.)).children(
                        waiting
                            .iter()
                            .take(OVERVIEW_WAITING)
                            .filter_map(|&index| self.overview_elsewhere_card(&found, index, cx)),
                    ),
                )
                .when(more > 0, |el| {
                    el.child(tag(
                        "overview-elsewhere-more",
                        format!("And {more} more, in the sidebar."),
                        colors().subtle,
                    ))
                })
                .into_any_element(),
        )
    }

    /// One thread that waits on another machine, in the overview.
    fn overview_elsewhere_card(
        &self,
        found: &plait_client::elsewhere::Elsewhere,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<Control> {
        let (thread, machine) = found.thread(index)?;
        let summary = &thread.summary;
        let name = summary
            .title
            .clone()
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| UNTITLED.to_owned());
        let card = nav::Card::new(summary, &machine.lists, name, None, now_ms());
        let palette = colors();
        let color = thread_row_colors(card.state, false).0;
        let state = match card.state {
            nav::ThreadRowState::FinishedUnread => "Finished",
            _ => card.spoken_state,
        };
        let wish = (machine.id.clone(), summary.id.clone());
        let opening = self.machines.connecting.as_ref() == Some(&machine.id)
            && self.machines.open_after_switch.as_ref() == Some(&wish);
        let tooltip = format!("{} · Opens on {}", card.title, machine.name);
        Some(
            nav_row(
                ("overview-elsewhere-card", index),
                format!("{}. {state} on {}", card.title, machine.name),
                false,
            )
            .w(px(290.))
            .h_auto()
            .px_3()
            .py_2()
            .gap_1()
            .flex_col()
            .items_stretch()
            .rounded(px(SURFACE_CORNER))
            .border_color(rgb(palette.border))
            .bg(rgb(palette.panel))
            .tooltip(move |_, cx| cx.new(|_| TextTooltip(tooltip.clone())).into())
            .child(
                row()
                    .gap_1()
                    .text_size(px(11.))
                    .h(px(16.))
                    .child(if opening {
                        running_mark(px(13.)).into_any_element()
                    } else {
                        card_mark(card.state, color, px(9.), true)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(color))
                            .child(state),
                    )
                    .child(
                        row()
                            .flex_shrink_0()
                            .max_w(px(120.))
                            .gap(px(3.))
                            .text_color(rgb(palette.subtle))
                            .child(
                                icon("machine")
                                    .size(px(11.))
                                    .flex_shrink_0()
                                    .text_color(rgb(self
                                        .tint_of(&machine.id)
                                        .unwrap_or(palette.subtle))),
                            )
                            .child(div().min_w_0().truncate().child(machine.name.clone())),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(13.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.strong))
                    .child(card.title),
            )
            .on_activate(cx, move |this, window, cx| {
                this.open_on_machine(wish.0.clone(), wish.1.clone(), window, cx)
            }),
        )
    }

    /// The tint the person gave a saved machine, as this theme draws it.
    fn tint_of(&self, machine: &MachineId) -> Option<u32> {
        let machine = self.preferences.value.machines.get(machine)?;
        Some(machine.tint?.color(colors()))
    }

    /// Moves the window to `machine` and opens `thread` there once that
    /// machine has listed it. It is the machine menu's switch: the window
    /// stays where it is until the machine answers, and a failure is shown
    /// on the machine's row in the menu.
    pub(super) fn open_on_machine(
        &mut self,
        machine: MachineId,
        thread: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overview(window, cx);
        self.navigation.menu = None;
        self.navigation.menu_return = None;
        self.use_machine(machine.clone(), window, cx);
        // Set after the switch starts, which clears what an earlier one left.
        if self.machines.connecting.as_ref() == Some(&machine) {
            self.machines.open_after_switch = Some((machine, thread));
        }
        cx.notify();
    }

    /// Opens the thread a card asked for, once the window is on its machine
    /// and that machine lists it. A thread that is gone by then opens
    /// nothing; the next switch forgets the wish.
    pub(super) fn open_pending_machine_thread(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((machine, thread)) = self.machines.open_after_switch.as_ref() else {
            return;
        };
        if *machine != self.machines.active
            || !self
                .host
                .connection
                .threads()
                .iter()
                .any(|listed| listed.id == *thread)
        {
            return;
        }
        let thread = thread.clone();
        self.machines.open_after_switch = None;
        self.select_host_thread(thread, window, cx);
    }

    /// The heading of a project that is only on other machines.
    pub(super) fn elsewhere_project_row(
        &self,
        index: usize,
        after: bool,
        folded: Option<usize>,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let found = self.elsewhere();
        let Some(project) = found.only.get(index) else {
            return div().into_any_element();
        };
        let names = found.machine_names(&project.copies);
        let key = project.key.clone();
        let expanded = !self.navigation.elsewhere_collapsed.contains(&key);
        column()
            .w_full()
            .when(after, |el| el.pt(px(12.)))
            .child(
                nav_row(
                    ("elsewhere-project", index),
                    format!("{} project, on {names}", project.name),
                    false,
                )
                .h(px(26.))
                .px(px(9.))
                .track_focus(focus)
                .role(Role::TreeItem)
                .aria_level(1)
                .aria_expanded(expanded)
                .child(icon(if expanded { "down" } else { "right" }).size(px(9.)))
                .child(
                    title(project.name.clone())
                        .text_size(px(11.))
                        .text_color(rgb(colors().subtle))
                        .font_weight(FontWeight::MEDIUM),
                )
                .child(machines_note(names))
                .when_some(folded, |el, count| {
                    el.child(
                        tag("elsewhere-folded-count", count.to_string(), colors().subtle)
                            .flex_shrink_0(),
                    )
                })
                .on_activate(cx, move |this, _, cx| {
                    if !this.navigation.elsewhere_collapsed.remove(&key) {
                        this.navigation.elsewhere_collapsed.insert(key.clone());
                    }
                    this.navigation.invalidate_rows();
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    /// A card for a thread on another machine.
    pub(super) fn elsewhere_card(
        &self,
        index: usize,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let found = self.elsewhere();
        let Some((thread, machine)) = found.thread(index) else {
            return div().into_any_element();
        };
        let summary = &thread.summary;
        let name = summary
            .title
            .clone()
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| UNTITLED.to_owned());
        let card = nav::Card::new(
            summary,
            &machine.lists,
            name,
            self.card_model_name(summary),
            now_ms(),
        );
        let palette = colors();
        use nav::ThreadRowState::*;
        let reachable = machine.online;
        let wish = (machine.id.clone(), summary.id.clone());
        // The window is on its way to this card's thread.
        let opening = self.machines.connecting.as_ref() == Some(&machine.id)
            && self.machines.open_after_switch.as_ref() == Some(&wish);
        let state_color = if reachable {
            thread_row_colors(card.state, false).0
        } else {
            palette.subtle
        };
        let emphasis = reachable && !matches!(card.state, Queued(_) | Other);
        let word = if reachable {
            card.word
        } else {
            Some("Not reachable")
        };
        let spoken = if reachable {
            card.spoken_state
        } else {
            "Not reachable"
        };
        let machine_name = machine.name.clone();
        let label = format!(
            "Thread {} on {machine_name} · {spoken}. {}{}{}",
            summary.id,
            card.title,
            if card.branch.is_some() {
                ". In its own worktree"
            } else {
                ""
            },
            if card.unread { ". Unread activity" } else { "" },
        );
        let tooltip = format!("{} · Opens on {machine_name}", card.title);
        let menu_id = card_menu_id(&machine.id, &summary.id);
        let menu_open = self.navigation.menu.as_ref() == Some(&menu_id);
        let (context_id, button_id) = (menu_id.clone(), menu_id.clone());
        let open = wish.clone();
        let details = card.details;
        let badge = row()
            .flex_shrink_0()
            .max_w(px(96.))
            .gap(px(3.))
            .child(
                icon("machine")
                    .size(px(11.))
                    .flex_shrink_0()
                    .text_color(rgb(self.tint_of(&machine.id).unwrap_or(palette.subtle))),
            )
            .child(div().min_w_0().truncate().child(machine_name.clone()));
        column()
            .w_full()
            .pb(px(2.))
            .relative()
            .group("elsewhere-card")
            .capture_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Right {
                        this.open_row_menu(context_id.clone(), window, cx);
                        window.prevent_default();
                    }
                }),
            )
            .child(
                nav_row(("elsewhere-thread", index), label, false)
                    .role(Role::TreeItem)
                    .aria_level(2)
                    .track_focus(focus)
                    .h_auto()
                    .flex_col()
                    .items_stretch()
                    // The same box as a card of the window's own machine.
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(7.))
                    .gap(px(3.))
                    .tooltip(move |_, cx| cx.new(|_| TextTooltip(tooltip.clone())).into())
                    .child(
                        row()
                            .line_height(px(16.))
                            .gap(px(2.))
                            .pr(px(19.))
                            .child(row().w(px(13.)).justify_center().flex_shrink_0().child(
                                if opening {
                                    running_mark(px(13.)).into_any_element()
                                } else {
                                    card_mark(card.state, state_color, px(7.), reachable)
                                },
                            ))
                            .child(
                                title(card.title)
                                    .text_size(px(12.))
                                    .when(emphasis, |el| {
                                        el.text_color(rgb(palette.strong))
                                            .font_weight(FontWeight::MEDIUM)
                                    })
                                    .when(!emphasis && reachable, |el| {
                                        el.text_color(rgb(palette.muted))
                                    })
                                    .when(!reachable, |el| el.text_color(rgb(palette.subtle))),
                            )
                            .when_some(word, |el, word| {
                                el.child(
                                    tag("elsewhere-status", word, state_color)
                                        .font_weight(FontWeight::MEDIUM)
                                        .flex_shrink_0(),
                                )
                            }),
                    )
                    .when_some(card.branch, |el, branch| {
                        el.child(
                            card_detail_line()
                                .font_family(mono())
                                .child(icon("branch").size(px(11.)).text_color(rgb(palette.subtle)))
                                .child(title(branch.to_owned())),
                        )
                    })
                    .child(
                        card_detail_line()
                            .when_some(details.as_ref().and_then(|d| d.harness), |el, harness| {
                                match harness_logo(harness) {
                                    Some(logo) => {
                                        el.child(logo.size(px(11.)).text_color(rgb(palette.subtle)))
                                    }
                                    None => el.child(div().child(harness.label())),
                                }
                            })
                            .child(match details.as_ref().and_then(|d| d.model.clone()) {
                                Some(model) => title(model.into_owned()),
                                None => div().flex_1(),
                            })
                            .when_some(details.and_then(|d| d.age), |el, age| {
                                el.child(div().flex_shrink_0().font_family(mono()).child(age))
                            })
                            .child(badge),
                    )
                    .on_activate(cx, move |this, window, cx| {
                        this.open_on_machine(open.0.clone(), open.1.clone(), window, cx)
                    }),
            )
            .child(
                icon_button(
                    ("elsewhere-actions", index),
                    "more",
                    format!("Actions for thread {} on {machine_name}", summary.id),
                )
                .absolute()
                .top(px(5.))
                .right(px(4.))
                .size(px(20.))
                .opacity(if menu_open { 1. } else { 0. })
                .group_hover("elsewhere-card", |s| s.opacity(1.))
                .focus_visible(|s| focused_control(s).opacity(1.))
                .on_activate(cx, move |this, window, cx| {
                    this.open_row_menu(button_id.clone(), window, cx);
                    cx.stop_propagation();
                }),
            )
            .when(menu_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(27.))
                        .right(px(4.))
                        .child(self.elsewhere_menu(menu_id, wish, machine_name, cx)),
                )
            })
            .into_any_element()
    }

    /// A card's menu acts on the window's machine, so another machine's
    /// card offers the one thing that can be done from here: going there.
    fn elsewhere_menu(
        &self,
        menu_id: String,
        wish: (MachineId, String),
        machine_name: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = self.row_menu_panel(menu_id, false, cx).child(
            button("elsewhere-open", format!("Open on {machine_name}"))
                .when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                    el.track_focus(focus)
                })
                .on_activate(cx, move |this, window, cx| {
                    this.open_on_machine(wish.0.clone(), wish.1.clone(), window, cx)
                }),
        );
        anchored_row_menu(panel)
    }
}
