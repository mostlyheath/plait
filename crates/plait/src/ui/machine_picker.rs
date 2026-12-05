//! Machine choices are derived from saved transports and the one live connection.
use super::{Plait, machine_update::Stage, settings::SettingsTab, theme::*};
use gpui::{prelude::*, *};
use plait_client::machines::{MachineId, Transport};

actions!(machines, [SwitchMachine, ReconnectMachine, AddMachine]);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = machines, no_json)]
pub(super) struct MachineNumber(pub usize);

pub(super) fn address(transport: &Transport) -> String {
    match transport {
        Transport::Local => "Local".into(),
        Transport::Ssh { destination, .. } => format!("SSH {}", destination.as_str()),
        Transport::Tailnet { host, port } => format!("Tailnet {host}:{port}"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Connected,
    Connecting,
    Offline,
}

fn state(current: bool, connected: bool, connecting: bool) -> Option<State> {
    current.then_some(if connecting {
        State::Connecting
    } else if connected {
        State::Connected
    } else {
        State::Offline
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Machine(MachineId),
    Reconnect,
    Update,
    Retry,
    Settings,
    AllMachines,
    WindowMachine,
    Add,
    Manage,
}

/// The menu has a find field once more machines than this are saved: the
/// same count as Settings → Providers, counted over the whole list.
const FIND_FROM: usize = super::settings_providers::FIND_FROM;

/// Where a machine's name starts in its row; what is said under the row
/// lines up with it.
const MACHINE_INSET: f32 = 28.;

fn cursor_key(key: &str, index: usize, count: usize) -> Option<usize> {
    match key {
        "up" => Some(index.saturating_sub(1)),
        "down" => Some((index + 1).min(count.saturating_sub(1))),
        _ => None,
    }
}

impl Plait {
    pub(super) fn machine_picker_actions<E: InteractiveElement>(
        &self,
        root: E,
        cx: &mut Context<Self>,
    ) -> E {
        let root = root
            .on_action(cx.listener(|this, _: &SwitchMachine, window, cx| {
                this.open_machine_picker(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &AddMachine, window, cx| this.open_add_machine(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ReconnectMachine, window, cx| {
                if !this.settings_open && this.machine_offline() {
                    this.activate_choice(Choice::Reconnect, window, cx);
                }
            }))
            // GPUI reports focus-out after drawing. A composer binding can dispatch
            // between the focus change and that frame.
            .capture_action(cx.listener(|this, _: &super::composer::Submit, _, cx| {
                this.dismiss_picker_before_composer(cx)
            }))
            .capture_action(cx.listener(|this, _: &super::composer::Cancel, _, cx| {
                this.dismiss_picker_before_composer(cx)
            }))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.machine_picker_key(&event.keystroke, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }));
        root.on_action(cx.listener(|this, action: &MachineNumber, window, cx| {
            this.pick_machine_number(action.0, window, cx)
        }))
    }

    fn dismiss_picker_before_composer(&mut self, cx: &mut Context<Self>) {
        if self.navigation.menu.as_deref() == Some("machines") {
            self.navigation.menu = None;
            cx.stop_propagation();
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn picker_state(&self, id: &MachineId) -> Option<State> {
        state(
            id == &self.machines.active,
            self.host.connection.connected,
            self.host.connection.connecting || self.machines.connecting.as_ref() == Some(id),
        )
    }

    pub(super) fn machine_offline(&self) -> bool {
        self.machines.connecting.is_none()
            && self.picker_state(&self.machines.active) == Some(State::Offline)
    }

    pub(super) fn open_machine_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_open {
            self.show_settings(false, window, cx);
        }
        self.close_overlay(true, window, cx);
        self.sidebar = true;
        self.navigation.menu = Some("machines".into());
        self.machines.details = None;
        self.machines.cursor = Some(Choice::Machine(self.machines.active.clone()));
        let index = self
            .preferences
            .value
            .machines
            .list()
            .iter()
            .position(|m| m.id == self.machines.active)
            .unwrap_or(0);
        // The find field, when drawn, is the menu's first child.
        let field = usize::from(self.preferences.value.machines.list().len() > FIND_FROM);
        self.machines.picker_scroll.scroll_to_item(index + field);
        // A long list has a field, and typing filters it, so it has focus
        // from the start. A short one has none; the menu itself takes focus
        // so the arrow keys and Return work.
        if self.preferences.value.machines.list().len() > FIND_FROM {
            let search = cx.new(|cx| {
                super::text_field::TextField::new("Find a machine", "Find a machine", cx).search()
            });
            cx.observe(&search, |this, _, cx| this.machine_search_changed(cx))
                .detach();
            window.focus(&search.focus_handle(cx), cx);
            self.machines.search = Some(search);
        } else {
            self.machines.search = None;
            window.focus(&self.machine_menu_focus, cx);
        }
        cx.notify();
    }

    /// What is typed in the menu's search field.
    fn machine_search(&self, cx: &App) -> String {
        self.machines
            .search
            .as_ref()
            .map(|field| field.read(cx).text().to_owned())
            .unwrap_or_default()
    }

    /// The highlight follows the filter: the first machine it keeps.
    fn machine_search_changed(&mut self, cx: &mut Context<Self>) {
        let choices = self.machine_choices(cx);
        let first = choices
            .iter()
            .find(|choice| matches!(choice, Choice::Machine(_)))
            .or_else(|| choices.iter().find(|choice| **choice == Choice::Add));
        self.machines.cursor = first.cloned();
        self.machines.picker_scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Closes the menu. Focus goes back to the control when the menu held it.
    pub(super) fn close_machine_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigation.menu = None;
        let search_focused = self
            .machines
            .search
            .take()
            .is_some_and(|search| search.focus_handle(cx).is_focused(window));
        if search_focused || self.machine_menu_focus.contains_focused(window, cx) {
            window.focus(&self.machine_trigger, cx);
        }
        cx.notify();
    }

    pub(super) fn machine_settings_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigation.menu = None;
        self.settings_tab = SettingsTab::Machines;
        self.show_settings(true, window, cx);
    }

    pub(super) fn pick_machine_number(
        &mut self,
        number: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.settings_open
            && let Some(machine) = self.preferences.value.machines.list().get(number - 1)
        {
            self.pick_machine(machine.id.clone(), window, cx);
        }
    }

    pub(super) fn pick_machine(
        &mut self,
        id: MachineId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_machine_menu(window, cx);
        if self.machines.active == id
            && self
                .machines
                .connecting
                .as_ref()
                .is_some_and(|pending| *pending != id)
        {
            self.cancel_machine_switch();
            if self.preferences.value.selected_machine != id {
                self.save_selected(id, cx);
            }
        } else if self.machines.active != id && self.machines.connecting.as_ref() != Some(&id) {
            self.use_machine(id, window, cx);
        }
        cx.notify();
    }

    fn machine_choices(&self, cx: &App) -> Vec<Choice> {
        let saved = self.preferences.value.machines.list();
        let addresses: Vec<String> = saved.iter().map(|m| address(&m.transport)).collect();
        let kept = plait_client::machine_links::filter(
            saved
                .iter()
                .zip(&addresses)
                .map(|(machine, address)| (machine.name.as_str(), address.as_str())),
            &self.machine_search(cx),
        );
        let mut choices = Vec::new();
        for m in kept.into_iter().map(|index| &saved[index]) {
            choices.push(Choice::Machine(m.id.clone()));
            if m.id == self.machines.active {
                if self.machine_offline() {
                    choices.push(Choice::Reconnect);
                }
                if self
                    .machines
                    .update
                    .as_ref()
                    .is_some_and(|u| u.id == m.id && matches!(u.stage, Stage::Available(_)))
                {
                    choices.push(Choice::Update);
                }
            }
            // A failed switch stays with its machine, under its row.
            if self.machines.failed_switch.as_ref() == Some(&m.id) {
                choices.push(Choice::Retry);
                if m.transport != Transport::Local {
                    choices.push(Choice::Settings);
                }
            }
        }
        if saved.len() > 1 {
            choices.extend([Choice::AllMachines, Choice::WindowMachine]);
        }
        choices.extend([Choice::Add, Choice::Manage]);
        choices
    }

    pub(super) fn activate_choice(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_machine_menu(window, cx);
        match choice {
            Choice::Machine(id) => self.pick_machine(id, window, cx),
            Choice::Reconnect => {
                if self.machine_offline() {
                    self.reconnect_host(window, cx);
                }
            }
            Choice::Retry => {
                if let Some(id) = self.machines.failed_switch.clone() {
                    self.use_machine(id, window, cx);
                }
            }
            // The sheet runs the checks again, and offers to install Plait
            // on a machine that answers but has none.
            Choice::Settings => {
                if let Some(id) = self.machines.failed_switch.clone() {
                    self.open_edit_connection(id, window, cx);
                }
            }
            Choice::AllMachines | Choice::WindowMachine => {
                use plait_client::preferences::SidebarMachines;
                let mut prefs = self.preferences.value.clone();
                prefs.sidebar_machines = if choice == Choice::AllMachines {
                    SidebarMachines::All
                } else {
                    SidebarMachines::Window(self.machines.active.clone())
                };
                self.set_preferences(prefs, super::jump::PreferenceGroup::View, cx);
            }
            Choice::Add => self.open_add_machine(window, cx),
            Choice::Manage | Choice::Update => self.machine_settings_page(window, cx),
        }
        cx.notify();
    }

    pub(super) fn machine_picker_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.navigation.menu.as_deref() != Some("machines")
            || self.settings_open
            || self.overlay.is_some()
            || key.modifiers != Modifiers::default()
            // Return and Escape belong to an input method while it composes.
            || self
                .machines
                .search
                .as_ref()
                .is_some_and(|field| field.read(cx).is_composing())
        {
            return false;
        }
        let choices = self.machine_choices(cx);
        let index = choices
            .iter()
            .position(|c| Some(c) == self.machines.cursor.as_ref());
        match key.key.as_str() {
            "escape" => self.close_machine_menu(window, cx),
            "enter" => {
                if let Some(index) = index {
                    self.activate_choice(choices[index].clone(), window, cx);
                }
            }
            key => {
                let Some(next) = cursor_key(key, index.unwrap_or(0), choices.len()) else {
                    return false;
                };
                self.machines.cursor = Some(choices[next].clone());
                let field = usize::from(self.machines.search.is_some());
                let empty = usize::from(!choices.iter().any(|c| matches!(c, Choice::Machine(_))));
                // Both radios scroll together as one panel child.
                let before = choices[..=next]
                    .iter()
                    .filter(|choice| {
                        matches!(
                            choice,
                            Choice::Machine(_) | Choice::AllMachines | Choice::Add | Choice::Manage
                        )
                    })
                    .count();
                self.machines
                    .picker_scroll
                    .scroll_to_item((before + field + empty).saturating_sub(1));
            }
        }
        cx.notify();
        true
    }

    pub(super) fn machine_menu(&self, height: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = column()
            .id("sidebar-machines-menu")
            .track_focus(&self.machine_menu_focus)
            .absolute()
            .top(px(super::navigation::MACHINE_MENU_TOP))
            .left(px(8.))
            .w(px(
                (self.panel_width(super::panels::Panel::Sidebar) - 16.).max(320.)
            ))
            // Never taller than the room under the switcher.
            .max_h((height * 0.8).min(height - px(super::navigation::MACHINE_MENU_TOP + 8.)))
            .overflow_y_scroll()
            .track_scroll(&self.machines.picker_scroll)
            .p_2()
            .gap_1()
            .border_1()
            .border_color(rgb(colors().edge))
            .rounded(px(SURFACE_CORNER))
            .shadow(floating_shadow())
            .bg(rgb(colors().raised))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if !this
                    .machines
                    .trigger_bounds
                    .get()
                    .is_some_and(|bounds| bounds.contains(&event.position))
                {
                    this.navigation.menu = None;
                    cx.notify();
                }
            }))
            .children(
                self.machines
                    .search
                    .clone()
                    .map(|field| div().flex_shrink_0().pb_1().child(field)),
            );
        let choices = self.machine_choices(cx);
        if !choices
            .iter()
            .any(|choice| matches!(choice, Choice::Machine(_)))
        {
            panel = panel.child(
                tag(
                    "machine-menu-empty",
                    format!("No machine matches “{}”.", self.machine_search(cx).trim()),
                    colors().subtle,
                )
                .px_2()
                .py_1(),
            );
        }
        let mut entries = choices.into_iter().peekable();
        while let Some(choice) = entries.next() {
            match choice {
                // One block per machine: its row, then a failed switch, then
                // its details, so the list scrolls by machine.
                Choice::Machine(id) => {
                    let mut line = row()
                        .gap_1()
                        .flex_shrink_0()
                        .child(self.machine_row(&id, cx));
                    while entries
                        .peek()
                        .is_some_and(|c| matches!(c, Choice::Reconnect | Choice::Update))
                    {
                        if let Some(action) = entries.next() {
                            line = line.child(self.picker_button(action, cx));
                        }
                    }
                    line = line.child(self.details_toggle(&id, cx));
                    let mut block = column().flex_shrink_0().child(line);
                    if entries.next_if(|c| *c == Choice::Retry).is_some() {
                        let edit = entries.next_if(|c| *c == Choice::Settings).is_some();
                        block = block.child(self.failed_switch_line(edit, cx));
                    }
                    if self.machines.details.as_ref() == Some(&id) {
                        block = block.child(self.machine_details(&id, cx));
                    }
                    panel = panel.child(block);
                }
                Choice::AllMachines => panel = panel.child(self.sidebar_choices(cx)),
                Choice::WindowMachine => {} // Drawn with its radio group.
                action => panel = panel.child(self.picker_button(action, cx)),
            }
        }
        panel
    }

    fn sidebar_choices(&self, cx: &Context<Self>) -> impl IntoElement {
        let mut group = column()
            .id("machine-sidebar-scope")
            .role(Role::RadioGroup)
            .aria_label("Sidebar shows")
            .audited()
            .flex_shrink_0()
            .py_1()
            .border_y_1()
            .border_color(rgb(colors().edge))
            .child(tag("sidebar-scope-heading", "Sidebar shows", colors().subtle).px_2());
        for (choice, id, label) in [
            (Choice::AllMachines, "sidebar-all-machines", "All machines"),
            (
                Choice::WindowMachine,
                "sidebar-window-machine",
                "Only this window's machine",
            ),
        ] {
            let chosen = (choice == Choice::AllMachines) == self.shows_all_machines();
            group = group.child(
                nav_row(id, label, false)
                    .role(Role::RadioButton)
                    .aria_toggled(if chosen {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .when(self.machines.cursor.as_ref() == Some(&choice), |el| {
                        el.border_color(rgb(colors().focus_edge))
                    })
                    .child(
                        div()
                            .size(px(12.))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(colors().subtle))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(chosen, |el| el.child(dot(colors().text))),
                    )
                    .child(label)
                    .on_activate(cx, move |this, window, cx| {
                        this.activate_choice(choice.clone(), window, cx)
                    }),
            );
        }
        group
    }

    /// One saved machine: its state mark, its name, what its host reports,
    /// and its Ctrl-number.
    fn machine_row(&self, id: &MachineId, cx: &Context<Self>) -> Control {
        use plait_client::machine_links::{Report, row_line, row_words};
        let saved = self.preferences.value.machines.list();
        let slot = saved.iter().position(|machine| machine.id == *id);
        let machine = slot.map(|slot| &saved[slot]).expect("listed machine");
        let id = machine.id.clone();
        let current = id == self.machines.active;
        let report = self.machine_report(&id);
        let words = row_words(&report, current);
        let reach = address(&machine.transport);
        let spoken = format!("{}, {}, {reach}", machine.name, row_line(&words));
        let connecting =
            self.machines.connecting.as_ref() == Some(&id) || matches!(report, Report::Checking);
        let mark = if connecting {
            running_mark(px(10.)).into_any_element()
        } else if matches!(report, Report::Reachable(_)) {
            dot(colors().mint).into_any_element()
        } else {
            // Hollow: a machine that does not answer has no state to colour.
            div()
                .size(px(7.))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(rgb(colors().subtle))
                .into_any_element()
        };
        let key = slot
            .map(|slot| self.shortcut_label(&format!("machine_jump.{}", slot + 1)))
            .unwrap_or_default();
        let mut said = row().min_w_0().gap(px(4.)).text_size(px(TYPE_META_SIZE));
        let last = words.len().saturating_sub(1);
        for (index, word) in words.into_iter().enumerate() {
            if index > 0 {
                said = said.child(
                    div()
                        .flex_shrink_0()
                        .text_color(rgb(colors().faint))
                        .child("·"),
                );
            }
            said = said.child(
                div()
                    // In a row made narrow by a button, the last word gives way.
                    .map(|el| {
                        if index == last {
                            el.min_w_0().truncate()
                        } else {
                            el.flex_shrink_0()
                        }
                    })
                    .text_color(rgb(if word.needs_you {
                        colors().amber
                    } else {
                        colors().subtle
                    }))
                    .child(word.text),
            );
        }
        nav_row(
            SharedString::from(format!("machine-use-{}", id.as_str())),
            spoken,
            current,
        )
        .flex_1()
        .h(px(42.))
        .when(
            self.machines.cursor.as_ref() == Some(&Choice::Machine(id.clone())),
            |el| el.border_color(rgb(colors().focus_edge)),
        )
        .child(
            row()
                .w(px(12.))
                .flex_shrink_0()
                .justify_center()
                .child(mark),
        )
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(machine.name.clone()))
                .child(said.overflow_hidden()),
        )
        .when(!key.is_empty(), |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(rgb(colors().subtle))
                    .child(key),
            )
        })
        // How the machine is reached, until the row opens to its details.
        .tooltip(move |_, cx| {
            cx.new(|_| super::thread_controls::TextTooltip(reach.clone()))
                .into()
        })
        .on_activate(cx, move |this, window, cx| {
            this.pick_machine(id.clone(), window, cx)
        })
    }

    /// Why the last switch to a machine failed, under its row, with the two
    /// ways on from it.
    fn failed_switch_line(&self, edit: bool, cx: &Context<Self>) -> Div {
        let reason = self
            .machines
            .failed_reason
            .clone()
            .unwrap_or_else(|| "The machine did not answer.".to_owned());
        let said = format!("Could not switch. {reason}");
        column()
            .pl(px(MACHINE_INSET))
            .pr_1()
            .pb_1()
            .gap_1()
            .child(
                tag("machine-switch-failed-text", said.clone(), colors().amber)
                    .id("machine-switch-failed")
                    .role(Role::Alert)
                    .aria_label(said)
                    .audited()
                    .line_height(px(16.)),
            )
            .child(
                row()
                    .gap_1()
                    .child(self.picker_button(Choice::Retry, cx))
                    .when(edit, |el| {
                        el.child(self.picker_button(Choice::Settings, cx))
                    }),
            )
    }

    /// Opens and closes a machine's details. One machine's are open at a time.
    fn details_toggle(&self, id: &MachineId, cx: &Context<Self>) -> Control {
        let open = self.machines.details.as_ref() == Some(id);
        let name = self
            .preferences
            .value
            .machines
            .get(id)
            .map(|machine| machine.name.clone())
            .unwrap_or_default();
        let id = id.clone();
        icon_button(
            SharedString::from(format!("machine-details-{}", id.as_str())),
            if open { "down" } else { "right" },
            format!("Details for {name}"),
        )
        .size(px(24.))
        .aria_expanded(open)
        .on_activate(cx, move |this, _, cx| {
            this.machines.details = (!open).then(|| id.clone());
            cx.notify();
        })
    }

    /// What a row opens to: how the machine is reached, its host's version
    /// when its link has read one, and what can be done with the entry.
    fn machine_details(&self, id: &MachineId, cx: &Context<Self>) -> Div {
        use plait_client::machine_links::Report;
        let Some(machine) = self.preferences.value.machines.get(id) else {
            return div();
        };
        let local = machine.transport == Transport::Local;
        let reach = if local {
            "The host on this Mac".to_owned()
        } else {
            address(&machine.transport)
        };
        let said = match self.machine_report(id) {
            Report::Reachable(reading) => match reading.host_version {
                Some(version) => format!("{reach} · Host {version}"),
                None => reach,
            },
            Report::Unreachable(reason) if *id != self.machines.active => {
                format!("{reach} · {reason}")
            }
            _ => reach,
        };
        let mut actions = row().gap_1().flex_wrap();
        if !local {
            let (rename, edit) = (id.clone(), id.clone());
            actions = actions
                .child(
                    button("machine-details-rename", "Rename…")
                        .aria_label(format!("Rename {}…", machine.name))
                        .on_activate(cx, move |this, window, cx| {
                            this.close_machine_menu(window, cx);
                            this.machine_settings_page(window, cx);
                            this.start_machine_rename(rename.clone(), window, cx);
                        }),
                )
                .child(
                    button("machine-details-edit", "Edit connection…")
                        .aria_label(format!("Edit the connection to {}…", machine.name))
                        .on_activate(cx, move |this, window, cx| {
                            this.close_machine_menu(window, cx);
                            this.open_edit_connection(edit.clone(), window, cx);
                        }),
                );
        }
        // The check asks the window's own connection, so it is this machine's only.
        if *id == self.machines.active && self.can_check_host_update() {
            actions = actions.child(
                button("machine-details-update", "Check for host update").on_activate(
                    cx,
                    |this, window, cx| {
                        this.close_machine_menu(window, cx);
                        this.machine_settings_page(window, cx);
                        this.check_host_update(cx);
                    },
                ),
            );
        }
        if !local {
            let remove = id.clone();
            actions = actions.child(
                button("machine-details-remove", "Remove…")
                    .aria_label(format!("Remove {}…", machine.name))
                    .on_activate(cx, move |this, window, cx| {
                        // Settings asks before anything is forgotten.
                        this.close_machine_menu(window, cx);
                        this.machine_settings_page(window, cx);
                        this.machines.build_cache.confirm_clear = false;
                        this.machines.confirm_remove = Some(remove.clone());
                    }),
            );
        }
        column()
            .pl(px(MACHINE_INSET))
            .pr_1()
            .pb_1()
            .gap_1()
            .child(tag("machine-details-reach", said, colors().subtle).line_height(px(16.)))
            .child(actions)
    }

    fn picker_button(&self, choice: Choice, cx: &Context<Self>) -> Control {
        let (id, label) = match choice {
            Choice::Reconnect => ("machine-reconnect", "Reconnect"),
            Choice::Update => ("machine-host-update", "Host update"),
            Choice::Retry => ("machine-retry", "Retry"),
            Choice::Settings => ("machine-error-settings", "Edit connection…"),
            Choice::Add => ("machine-add", "Add machine…"),
            Choice::Manage => ("machine-manage", "Manage machines…"),
            Choice::Machine(_) | Choice::AllMachines | Choice::WindowMachine => {
                unreachable!("dedicated picker rows")
            }
        };
        button(id, label)
            .flex_shrink_0()
            .when(self.machines.cursor.as_ref() == Some(&choice), |el| {
                el.border_color(rgb(colors().focus_edge))
            })
            .on_activate(cx, move |this, window, cx| {
                this.activate_choice(choice.clone(), window, cx)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{State, cursor_key, state};
    #[test]
    fn only_current_has_link_state() {
        for connected in [true, false] {
            for connecting in [true, false] {
                assert_eq!(state(false, connected, connecting), None);
            }
        }
        assert_eq!(state(true, true, false), Some(State::Connected));
        assert_eq!(state(true, false, true), Some(State::Connecting));
        assert_eq!(state(true, false, false), Some(State::Offline));
    }
    #[test]
    fn arrow_keys_stay_in_list() {
        assert_eq!(cursor_key("up", 0, 3), Some(0));
        assert_eq!(cursor_key("down", 0, 3), Some(1));
        assert_eq!(cursor_key("down", 2, 3), Some(2));
        assert_eq!(cursor_key("m", 1, 3), None);
    }
}
