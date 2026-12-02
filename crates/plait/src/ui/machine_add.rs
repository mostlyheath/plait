//! The Add machine sheet. It asks for the machine, then reaches it, looks for
//! Plait's host and connects, each on the background executor. Nothing is
//! saved until the machine has answered.
use super::{
    Plait, actions, jump::PreferenceGroup, text_field::TextField, theme::*,
    thread_controls::TextTooltip,
};
use gpui::{prelude::*, *};
use plait_client::{
    host::Client,
    machine_add::{Check, CheckState, Flow, Line, Next, Reached, Typed, Via},
    machine_suggestions::{self, Known, Source},
    machines::{MachineId, Transport},
    remote::{install, ssh::SshOptions, tailnet},
    update,
};

/// Something that may block when dropped, such as a link to another machine.
/// It is dropped on the background executor, wherever it is let go.
struct Held<T: Send + 'static> {
    value: Option<T>,
    executor: BackgroundExecutor,
}

impl<T: Send + 'static> Held<T> {
    fn new(value: T, executor: BackgroundExecutor) -> Self {
        Self {
            value: Some(value),
            executor,
        }
    }

    fn take(&mut self) -> Option<T> {
        self.value.take()
    }
}

impl<T: Send + 'static> Drop for Held<T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            self.executor.spawn(async move { drop(value) }).detach();
        }
    }
}

pub(super) struct AddMachine {
    pub(super) focus: FocusHandle,
    pub(super) machine: Entity<TextField>,
    pub(super) ssh_port: Entity<TextField>,
    pub(super) store: Entity<TextField>,
    pub(super) tailnet_port: Entity<TextField>,
    /// The name to save the machine under, once it has answered.
    pub(super) name: Entity<TextField>,
    pub(super) via: Via,
    pub(super) options_open: bool,
    pub(super) flow: Flow,
    /// Why Continue, or saving, was refused.
    pub(super) error: Option<String>,
    /// The link the last check opened, so switching does not open another.
    client: Option<Held<Client>>,
    /// SSH aliases and Tailscale machines read on this Mac, to suggest.
    pub(super) known: Known,
    /// The saved machine whose connection this sheet changes, and its name;
    /// `None` when it adds one.
    pub(super) editing: Option<(MachineId, String)>,
    /// Opened from Settings → Machines, which returns when the sheet closes.
    from_settings: bool,
    restore: Option<FocusHandle>,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl AddMachine {
    fn typed(&self, cx: &App) -> Typed {
        let read = |field: &Entity<TextField>| field.read(cx).text().to_owned();
        Typed {
            machine: read(&self.machine),
            via: self.via,
            ssh_port: read(&self.ssh_port),
            store: read(&self.store),
            tailnet_port: read(&self.tailnet_port),
        }
    }

    /// What was typed changed: checks made for the old words say nothing now.
    fn forget_checks(&mut self) {
        self.flow.cancel();
        self.client = None;
        self.error = None;
    }

    fn fields(&self) -> [&Entity<TextField>; 5] {
        [
            &self.machine,
            &self.ssh_port,
            &self.store,
            &self.tailnet_port,
            &self.name,
        ]
    }
}

fn sheet_action_allowed(id: &str) -> bool {
    matches!(
        id,
        "app.quit" | "window.minimize" | "focus.next" | "focus.previous"
    )
}

fn ssh_options(transport: &Transport) -> Option<SshOptions> {
    match transport {
        Transport::Ssh { port, store, .. } => Some(SshOptions {
            port: *port,
            store: store.clone(),
            ..SshOptions::default()
        }),
        _ => None,
    }
}

/// Blocking. Asks the machine to answer, the way it will be reached.
fn reach(transport: &Transport) -> Result<Reached, String> {
    match transport {
        Transport::Local => Err("This Mac is already here.".into()),
        Transport::Ssh { destination, .. } => {
            let options = ssh_options(transport).unwrap_or_default();
            install::probe(destination, &options)
                .map(Reached::Ssh)
                .map_err(|error| error.to_string())
        }
        Transport::Tailnet { host, port } => tailnet::connect(host, *port)
            .map(|_link| Reached::Tailnet)
            .map_err(|error| error.to_string()),
    }
}

fn state_word(state: &CheckState) -> &'static str {
    match state {
        CheckState::Waiting => "Not started",
        CheckState::Running => "Checking",
        CheckState::Passed => "Passed",
        CheckState::Missing { .. } => "Needs you",
        CheckState::Installing => "Installing",
        CheckState::Failed { .. } => "Failed",
    }
}

fn check_mark(state: &CheckState) -> AnyElement {
    let slot = || {
        div()
            .size(px(16.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
    };
    match state {
        CheckState::Running | CheckState::Installing => {
            slot().child(running_mark(px(13.))).into_any_element()
        }
        CheckState::Passed => slot()
            .child(icon("check").size(px(13.)).text_color(rgb(colors().mint)))
            .into_any_element(),
        CheckState::Failed { .. } => slot().child(dot(colors().red)).into_any_element(),
        CheckState::Missing { .. } => slot().child(dot(colors().amber)).into_any_element(),
        CheckState::Waiting => slot()
            .child(
                div()
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(colors().subtle)),
            )
            .into_any_element(),
    }
}

fn label(id: &'static str, text: &'static str) -> Div {
    tag(id, text, colors().muted)
        .text_size(px(TYPE_CONTROL_SIZE))
        .font_weight(TYPE_MEDIUM)
}

fn hint(id: &'static str, text: impl Into<SharedString>) -> Div {
    tag(id, text, colors().subtle).line_height(px(16.))
}

impl Plait {
    /// Opens the sheet. From Settings it takes Settings' place and gives it back.
    pub(super) fn open_add_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_machine_sheet(None, window, cx);
    }

    /// Opens the sheet on a saved machine's connection. Saving keeps the
    /// entry, so its drafts and tabs stay with it.
    pub(super) fn open_edit_connection(
        &mut self,
        id: MachineId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_machine_sheet(Some(id), window, cx);
    }

    fn open_machine_sheet(
        &mut self,
        editing: Option<MachineId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.machines.add.is_some() {
            return;
        }
        let editing = match editing {
            None => None,
            Some(id) => match self.preferences.value.machines.get(&id) {
                // This Mac has no connection to change.
                Some(machine) if machine.transport != Transport::Local => Some(machine.clone()),
                _ => return,
            },
        };
        let typed = editing
            .as_ref()
            .map(|machine| plait_client::machine_add::typed(&machine.transport))
            .unwrap_or_default();
        let from_settings = self.settings_open;
        let restore = if from_settings {
            self.show_settings(false, window, cx);
            None
        } else {
            window.focused(cx)
        };
        self.navigation.menu = None;
        self.close_overlay(false, window, cx);
        let field = super::settings_machines::field;
        let machine = field(
            "Machine",
            "workstation, you@workstation, or an SSH alias",
            cx,
        );
        let ssh_port = field("SSH port", "22", cx);
        let store = field("Plait store on that machine", "Default", cx);
        let tailnet_port = field("Tailscale port", "7419", cx);
        let name = field("Name", "Name", cx);
        // Filled before the fields are watched, so nothing reads it as an edit.
        for (input, text) in [
            (&machine, &typed.machine),
            (&ssh_port, &typed.ssh_port),
            (&store, &typed.store),
            (&tailnet_port, &typed.tailnet_port),
        ] {
            input.update(cx, |input, cx| input.set_text(text, cx));
        }
        let options_open =
            typed.via == Via::Tailnet || !typed.ssh_port.is_empty() || !typed.store.is_empty();
        let focus = cx.focus_handle();
        let mut subscriptions = Vec::new();
        for input in [&machine, &ssh_port, &store, &tailnet_port] {
            subscriptions.push(cx.subscribe(input, |this, _, _, cx| {
                if let Some(sheet) = this.machines.add.as_mut() {
                    sheet.forget_checks();
                    cx.notify();
                }
            }));
        }
        subscriptions.push(cx.subscribe(&name, |this, _, _, cx| {
            if let Some(sheet) = this.machines.add.as_mut() {
                sheet.error = None;
                cx.notify();
            }
        }));
        subscriptions.push(cx.on_focus_out(&focus, window, |this, _, window, cx| {
            if let Some(sheet) = &this.machines.add
                && this.overlay.is_none()
                && window.is_window_active()
                && !sheet.focus.contains_focused(window, cx)
            {
                window.focus(&sheet.focus, cx);
            }
        }));
        window.focus(&machine.focus_handle(cx), cx);
        self.machines.add = Some(AddMachine {
            focus,
            machine,
            ssh_port,
            store,
            tailnet_port,
            name,
            via: typed.via,
            options_open,
            flow: Flow::default(),
            error: None,
            client: None,
            known: Known::default(),
            editing: editing.map(|machine| (machine.id, machine.name)),
            from_settings,
            restore,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        });
        self.cover_workspace(window, cx);
        self.read_machine_suggestions(cx);
        cx.notify();
    }

    /// Reads the SSH configuration and Tailscale's list in the background.
    /// Scenes set what is known themselves.
    fn read_machine_suggestions(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        let task = cx
            .background_executor()
            .spawn(async { machine_suggestions::read() });
        cx.spawn(async move |this, cx| {
            let known = task.await;
            let _ = this.update(cx, |this, cx| {
                // What is read does not depend on which sheet asked.
                if let Some(sheet) = this.machines.add.as_mut() {
                    sheet.known = known;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Machines to offer under the field, until the checks start.
    fn add_machine_suggestions(
        &self,
        sheet: &AddMachine,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if sheet.flow.started() {
            return None;
        }
        let typed = sheet.machine.read(cx).text().to_owned();
        let mut offered =
            machine_suggestions::suggest(&sheet.known, &self.preferences.value.machines, &typed);
        // An SSH alias means nothing to a direct Tailscale connection.
        if sheet.via == Via::Tailnet {
            offered.retain(|suggestion| suggestion.source == Source::Tailscale);
        }
        if offered.is_empty() {
            return None;
        }
        let chips = offered.into_iter().enumerate().map(|(index, suggestion)| {
            let machine = suggestion.machine.clone();
            button(("add-machine-suggestion", index), "")
                .aria_label(format!("{}, {}", suggestion.machine, suggestion.detail))
                .h(px(24.))
                .px(px(8.))
                .gap(px(6.))
                .border_color(rgb(colors().border))
                .text_size(px(TYPE_META_SIZE))
                .child(
                    div()
                        .text_color(rgb(colors().text))
                        .child(suggestion.machine),
                )
                .child(
                    div()
                        .text_color(rgb(colors().subtle))
                        .child(suggestion.detail),
                )
                .on_activate(cx, move |this, window, cx| {
                    let Some(sheet) = this.machines.add.as_ref() else {
                        return;
                    };
                    let field = sheet.machine.clone();
                    field.update(cx, |field, cx| field.set_text(&machine, cx));
                    window.focus(&field.focus_handle(cx), cx);
                })
        });
        Some(
            row()
                .id("add-machine-suggestions")
                .role(Role::Group)
                .aria_label("Suggestions")
                .audited()
                .flex_wrap()
                .gap(px(6.))
                .children(chips)
                .into_any_element(),
        )
    }

    /// Closes the sheet and saves nothing. A check still running is dropped
    /// when it answers.
    pub(super) fn close_add_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = self.machines.add.take() else {
            return;
        };
        self.cover_workspace(window, cx);
        if sheet.from_settings {
            self.machine_settings_page(window, cx);
        } else {
            let restore = sheet.restore.filter(|focus| focus.is_rendered(window));
            window.focus(restore.as_ref().unwrap_or(&self.focus), cx);
        }
        cx.notify();
    }

    fn set_add_machine_via(&mut self, via: Via, cx: &mut Context<Self>) {
        if let Some(sheet) = self.machines.add.as_mut()
            && sheet.via != via
        {
            sheet.via = via;
            sheet.forget_checks();
            cx.notify();
        }
    }

    /// Continue, or Retry: checks what is typed, from the first check.
    pub(super) fn check_add_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = &self.preferences.value.machines;
        let Some(sheet) = self.machines.add.as_mut() else {
            return;
        };
        if sheet.flow.busy() {
            return;
        }
        sheet.client = None;
        let typed = sheet.typed(cx);
        let editing = sheet.editing.as_ref().map(|(id, _)| id);
        match sheet.flow.begin(&typed, saved, editing) {
            Err(error) => sheet.error = Some(error),
            Ok((epoch, transport)) => {
                sheet.error = None;
                self.reach_add_machine(epoch, transport, window, cx);
            }
        }
        cx.notify();
    }

    fn reach_add_machine(
        &mut self,
        epoch: u64,
        transport: Transport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Scenes set each check's result themselves.
        if cfg!(test) {
            return;
        }
        let task = cx
            .background_executor()
            .spawn(async move { reach(&transport) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(sheet) = this.machines.add.as_mut() else {
                    return;
                };
                let next = sheet.flow.reached(epoch, result);
                this.follow_add_machine(epoch, next, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn follow_add_machine(
        &mut self,
        epoch: u64,
        next: Next,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Next::Connect(transport) = next else {
            return;
        };
        if cfg!(test) {
            return;
        }
        let executor = cx.background_executor().clone();
        let holder = executor.clone();
        let task = cx.background_executor().spawn(async move {
            Held::new(super::settings_machines::probe_machine(transport), holder)
        });
        cx.spawn_in(window, async move |this, cx| {
            let mut held = task.await;
            let _ = this.update_in(cx, |this, _, cx| {
                let saved = &this.preferences.value.machines;
                let Some(sheet) = this.machines.add.as_mut() else {
                    return;
                };
                // The sheet was edited or reopened while this connected.
                if sheet.flow.epoch() != epoch {
                    return;
                }
                match held.take() {
                    Some(Ok(client)) => {
                        sheet.flow.connected(epoch, Ok(()), saved);
                        sheet.client = Some(Held::new(client, executor));
                    }
                    Some(Err(error)) => sheet.flow.connected(epoch, Err(error.to_string()), saved),
                    None => return,
                }
                this.name_added_machine(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts the name the machine gave itself in the name field, to be changed.
    pub(super) fn name_added_machine(&mut self, cx: &mut Context<Self>) {
        let Some(sheet) = self.machines.add.as_ref() else {
            return;
        };
        let Some(ready) = sheet.flow.ready() else {
            return;
        };
        let field = sheet.name.clone();
        field.update(cx, |field, cx| field.set_text(&ready.name, cx));
        if let Some(sheet) = self.machines.add.as_mut() {
            sheet.error = None;
        }
    }

    /// Installs the newest host on the machine, then connects to it.
    pub(super) fn install_from_add_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = self.machines.add.as_mut() else {
            return;
        };
        let Some(platform) = sheet.flow.install_platform().map(str::to_owned) else {
            return;
        };
        let Some(Transport::Ssh { destination, .. }) = sheet.flow.transport().cloned() else {
            return;
        };
        let Some(options) = sheet.flow.transport().and_then(ssh_options) else {
            return;
        };
        if !sheet.flow.install_started() {
            return;
        }
        let epoch = sheet.flow.epoch();
        cx.notify();
        if cfg!(test) {
            return;
        }
        let task = cx.background_executor().spawn(async move {
            // This Mac checks the signed release; the machine checks the download.
            let release = update::host_release(&platform).map_err(|e| e.to_string())?;
            install::install(&destination, &options, &release)
                .map(|installed| installed.linger)
                .map_err(|e| e.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(sheet) = this.machines.add.as_mut() else {
                    return;
                };
                let next = sheet.flow.installed(epoch, result);
                this.follow_add_machine(epoch, next, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves the machine that answered, and switches to it when asked.
    pub(super) fn finish_add_machine(
        &mut self,
        switch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(sheet) = self.machines.add.as_mut() else {
            return;
        };
        let Some(ready) = sheet.flow.ready() else {
            return;
        };
        if sheet.editing.is_some() {
            self.save_edited_connection(ready.transport, window, cx);
            return;
        }
        let name = sheet.name.read(cx).text().trim().to_owned();
        let mut value = self.preferences.value.clone();
        let id = match value.machines.add(name.clone(), ready.transport) {
            Ok(id) => id,
            Err(error) => {
                sheet.error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(mut sheet) = self.machines.add.take() else {
            return;
        };
        let client = sheet.client.take().and_then(|mut held| held.take());
        self.set_preferences(value, PreferenceGroup::Machines, cx);
        self.cover_workspace(window, cx);
        if switch {
            self.cancel_machine_switch();
            self.machines.install = None;
            self.machines.update = None;
            self.machines.note = Some((format!("Using {name}."), false));
            window.focus(&self.focus, cx);
            match client {
                Some(client) => self.finish_machine_switch(client, id, false, window, cx),
                None => self.use_machine(id, window, cx),
            }
        } else {
            if let Some(client) = client {
                drop(Held::new(client, cx.background_executor().clone()));
            }
            self.machines.note = Some((format!("Added {name}."), false));
            if sheet.from_settings {
                self.machine_settings_page(window, cx);
            } else {
                let restore = sheet
                    .restore
                    .take()
                    .filter(|focus| focus.is_rendered(window));
                window.focus(restore.as_ref().unwrap_or(&self.focus), cx);
                self.show_toast(
                    "machine-added",
                    format!("Added {name}"),
                    "Switch to it from the machine menu.".into(),
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// Saves a changed connection on its entry. The machine in use moves to
    /// the link the checks opened.
    fn save_edited_connection(
        &mut self,
        transport: Transport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((id, name)) = self.machines.add.as_ref().and_then(|s| s.editing.clone()) else {
            return;
        };
        let mut value = self.preferences.value.clone();
        if let Err(error) = value.machines.set_transport(&id, transport) {
            if let Some(sheet) = self.machines.add.as_mut() {
                sheet.error = Some(error);
            }
            cx.notify();
            return;
        }
        let Some(mut sheet) = self.machines.add.take() else {
            return;
        };
        let client = sheet.client.take().and_then(|mut held| held.take());
        self.set_preferences(value, PreferenceGroup::Machines, cx);
        self.cover_workspace(window, cx);
        self.machines.note = Some((format!("Saved the connection to {name}."), false));
        match client {
            Some(client) if self.machines.active == id => {
                self.cancel_machine_switch();
                self.finish_machine_switch(client, id, false, window, cx);
            }
            Some(client) => drop(Held::new(client, cx.background_executor().clone())),
            None => {}
        }
        if sheet.from_settings {
            self.machine_settings_page(window, cx);
        } else {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Shields workspace shortcuts and traps Tab, Escape and Return while the
    /// sheet is open.
    pub(super) fn add_machine_shortcuts(
        &self,
        mut root: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if self.machines.add.is_none() {
            return root;
        }
        for action in actions::ACTIONS
            .iter()
            .filter(|action| !sheet_action_allowed(action.id))
        {
            root = root.on_boxed_action(action.action().as_ref(), |_, _, _| {});
        }
        root.on_action(cx.listener(|this, _: &super::Tab, window, cx| {
            this.add_machine_focus_step(true, window, cx);
        }))
        .on_action(cx.listener(|this, _: &super::BackTab, window, cx| {
            this.add_machine_focus_step(false, window, cx);
        }))
        .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            let Some(sheet) = &this.machines.add else {
                return;
            };
            if this.overlay.is_some()
                || event.keystroke.modifiers.modified()
                || sheet
                    .fields()
                    .iter()
                    .any(|field| field.read(cx).is_composing())
            {
                return;
            }
            match event.keystroke.key.as_str() {
                "escape" => {
                    this.close_add_machine(window, cx);
                    cx.stop_propagation();
                }
                // Return in a field is the sheet's main button.
                "enter"
                    if sheet
                        .fields()
                        .iter()
                        .any(|field| field.focus_handle(cx).is_focused(window)) =>
                {
                    if sheet.flow.ready().is_some() {
                        this.finish_add_machine(true, window, cx);
                    } else {
                        this.check_add_machine(window, cx);
                    }
                    cx.stop_propagation();
                }
                _ => {}
            }
        }))
    }

    fn add_machine_focus_step(&self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sheet) = &self.machines.add else {
            return;
        };
        if !sheet.focus.is_rendered(window) {
            window.focus(&sheet.focus, cx);
            return;
        }
        let start = window.focused(cx);
        loop {
            if forward {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            if sheet.focus.contains_focused(window, cx) {
                break;
            }
            if window.focused(cx) == start {
                window.focus(&sheet.focus, cx);
                break;
            }
        }
    }

    fn add_machine_options(&self, sheet: &AddMachine, cx: &mut Context<Self>) -> Div {
        let open = sheet.options_open;
        let toggle = button("add-machine-options", "")
            .aria_label("Connection options")
            .aria_expanded(open)
            .gap(px(6.))
            .px(px(6.))
            .child(
                icon(if open { "down" } else { "right" })
                    .size(px(11.))
                    .text_color(rgb(colors().muted)),
            )
            .child("Connection options")
            .on_activate(cx, |this, _, cx| {
                if let Some(sheet) = this.machines.add.as_mut() {
                    sheet.options_open = !sheet.options_open;
                    cx.notify();
                }
            });
        let mut options = column().gap(px(10.)).child(row().child(toggle));
        if !open {
            return options;
        }
        let ssh = sheet.via == Via::Ssh;
        options = options.child(
            column()
                .gap(px(5.))
                .child(label("add-machine-via-label", "Connect over"))
                .child(
                    row().child(
                        segmented()
                            .id("add-machine-via")
                            .role(Role::TabList)
                            .aria_label("Connect over")
                            .audited()
                            .child(segment("add-machine-via-ssh", "SSH", ssh).on_activate(
                                cx,
                                |this, _, cx| this.set_add_machine_via(Via::Ssh, cx),
                            ))
                            .child(
                                segment("add-machine-via-tailnet", "Tailscale directly", !ssh)
                                    .on_activate(cx, |this, _, cx| {
                                        this.set_add_machine_via(Via::Tailnet, cx)
                                    }),
                            ),
                    ),
                )
                .child(hint(
                    "add-machine-via-hint",
                    if ssh {
                        "SSH works over Tailscale too: type the machine's Tailscale name. Plait can install and update its host this way."
                    } else {
                        "For a machine that runs plait-host serve --tailnet and allows your Tailscale login. Plait cannot install or update its host this way."
                    },
                )),
        );
        let field = |id: &'static str, text: &'static str, input: &Entity<TextField>| {
            column()
                .gap(px(5.))
                .flex_1()
                .min_w_0()
                .child(label(id, text))
                .child(input.clone())
        };
        if ssh {
            options.child(
                row()
                    .gap_3()
                    .items_start()
                    .child(
                        field("add-machine-port-label", "SSH port", &sheet.ssh_port)
                            .flex_none()
                            .w(px(110.)),
                    )
                    .child(field(
                        "add-machine-store-label",
                        "Plait store on that machine",
                        &sheet.store,
                    )),
            )
        } else {
            options.child(
                row().child(
                    field(
                        "add-machine-tailnet-port-label",
                        "Port",
                        &sheet.tailnet_port,
                    )
                    .flex_none()
                    .w(px(110.)),
                ),
            )
        }
    }

    fn add_machine_line(&self, index: usize, line: &Line, cx: &mut Context<Self>) -> Div {
        let words_tint = match &line.state {
            CheckState::Waiting => colors().subtle,
            CheckState::Failed { .. } => colors().red,
            _ => colors().text,
        };
        let spoken = match &line.note {
            Some(note) => format!("{}: {} {note}", state_word(&line.state), line.words),
            None => format!("{}: {}", state_word(&line.state), line.words),
        };
        let install = (line.check == Check::Host
            && matches!(line.state, CheckState::Missing { blocker: None }))
        .then(|| {
            let target = self
                .machines
                .add
                .as_ref()
                .and_then(|sheet| sheet.flow.target())
                .unwrap_or_else(|| "that machine".into());
            row().pt(px(4.)).child(
                toned_button(
                    "add-machine-install",
                    format!("Install Plait on {target}"),
                    Tone::Primary,
                )
                .aria_description(plait_client::machine_add::INSTALL_NOTE)
                .on_activate(cx, |this, window, cx| {
                    this.install_from_add_machine(window, cx)
                }),
            )
        });
        row()
            .gap(px(8.))
            .items_start()
            .child(div().pt(px(2.)).child(check_mark(&line.state)))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .id(("add-machine-check", index))
                            .role(Role::ListItem)
                            .aria_label(spoken)
                            .audited()
                            .text_size(px(TYPE_CONTROL_SIZE))
                            .line_height(px(20.))
                            .text_color(rgb(words_tint))
                            .child(line.words.clone()),
                    )
                    .when_some(line.note.clone(), |el, note| {
                        el.child(
                            div()
                                .text_size(px(TYPE_META_SIZE))
                                .line_height(px(16.))
                                .text_color(rgb(colors().muted))
                                .child(note),
                        )
                    })
                    .children(install),
            )
    }

    pub(super) fn add_machine_sheet(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let _above = super::theme::AboveModal::enter();
        let Some(sheet) = &self.machines.add else {
            return div();
        };
        let palette = colors();
        let viewport = window.viewport_size();
        let lines = sheet.flow.lines();
        let ready = sheet.flow.ready();
        let busy = sheet.flow.busy();
        let failed = sheet.flow.failed();
        let started = sheet.flow.started();

        let mut body = column()
            .id("add-machine-body")
            .overflow_y_scroll()
            .track_scroll(&sheet.scroll)
            .flex_1()
            .min_h_0()
            .px(px(24.))
            .py(px(16.))
            .gap(px(14.))
            .child(
                column()
                    .gap(px(5.))
                    .child(label("add-machine-label", "Machine"))
                    .child(sheet.machine.clone())
                    .child(hint(
                        "add-machine-hint",
                        match sheet.via {
                            Via::Ssh => "A host name, user@host, or an alias from your SSH config. Plait uses your own SSH keys and never asks for a password.",
                            Via::Tailnet => "The machine's Tailscale name or address.",
                        },
                    ))
                    .children(self.add_machine_suggestions(sheet, cx)),
            )
            .child(self.add_machine_options(sheet, cx));
        if !lines.is_empty() {
            body = body.child(
                column()
                    .id("add-machine-checks")
                    .role(Role::List)
                    .aria_label("Checks")
                    .audited()
                    .gap(px(8.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    .children(
                        lines
                            .iter()
                            .enumerate()
                            .map(|(index, line)| self.add_machine_line(index, line, cx)),
                    ),
            );
        }
        let editing = sheet.editing.as_ref().map(|(_, name)| name.clone());
        let title = match &editing {
            Some(name) => format!("Edit the connection to {name}"),
            None => "Add a machine".to_owned(),
        };
        if let Some(ready) = ready.as_ref().filter(|_| editing.is_none()) {
            body = body.child(
                column()
                    .gap(px(5.))
                    .child(label("add-machine-name-label", "Name"))
                    .child(sheet.name.clone())
                    .child(hint(
                        "add-machine-name-hint",
                        "What the machine calls itself. Plait shows this name everywhere; change it if you like.",
                    ))
                    .when_some(ready.installed_note.clone(), |el, note| {
                        el.child(
                            tag("add-machine-linger", note, palette.amber).line_height(px(16.)),
                        )
                    }),
            );
        }
        if let Some(error) = sheet.error.clone() {
            body = body.child(
                tag("add-machine-error-text", error.clone(), palette.red)
                    .id("add-machine-error")
                    .role(Role::Alert)
                    .aria_label(error)
                    .audited(),
            );
        }

        let name = sheet.name.read(cx).text().trim().to_owned();
        let mut buttons = row().flex_shrink_0().gap_2().child(
            button("add-machine-cancel", "Cancel")
                .on_activate(cx, |this, window, cx| this.close_add_machine(window, cx)),
        );
        buttons = if ready.is_some() && editing.is_some() {
            buttons.child(
                toned_button("add-machine-save", "Save", Tone::Primary)
                    .aria_description("Use this connection for the machine from now on.")
                    .on_activate(cx, |this, window, cx| {
                        this.finish_add_machine(false, window, cx)
                    }),
            )
        } else if ready.is_some() {
            let switch = if name.is_empty() {
                "Switch to it".to_owned()
            } else {
                format!("Switch to {name}")
            };
            buttons
                .child(
                    button("add-machine-keep", "Add without switching")
                        .on_activate(cx, |this, window, cx| {
                            this.finish_add_machine(false, window, cx)
                        }),
                )
                .child(
                    toned_button("add-machine-switch", switch, Tone::Primary)
                        .max_w(px(220.))
                        .on_activate(cx, |this, window, cx| {
                            this.finish_add_machine(true, window, cx)
                        }),
                )
        } else {
            let (words, tip) = if busy {
                ("Checking…", "Waiting for the machine to answer.")
            } else if failed {
                ("Retry", "Run the checks again.")
            } else if started {
                ("Check again", "Run the checks again.")
            } else {
                (
                    "Continue",
                    "Reach the machine and look for Plait. Nothing is saved yet.",
                )
            };
            buttons.child(
                toned_button(
                    "add-machine-continue",
                    words,
                    if started && !failed && !busy {
                        Tone::Filled
                    } else {
                        Tone::Primary
                    },
                )
                .disabled(busy)
                .aria_description(tip)
                .tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.into())).into())
                .when(!busy, |el| {
                    el.on_activate(cx, |this, window, cx| this.check_add_machine(window, cx))
                }),
            )
        };

        let panel = column()
            .id("add-machine-sheet")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .audited()
            .track_focus(&sheet.focus)
            .tab_group()
            .tab_stop(false)
            .w(px(520.).min(viewport.width - px(48.)))
            .max_h(px(640.).min(viewport.height - px(64.)))
            .overflow_hidden()
            .rounded(px(SURFACE_CORNER))
            .shadow(floating_shadow())
            .border_1()
            .border_color(rgb(palette.edge))
            .bg(rgb(palette.raised))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.overlay.is_none() {
                    this.close_add_machine(window, cx);
                }
            }))
            .child(
                row()
                    .flex_shrink_0()
                    .px(px(24.))
                    .py(px(14.))
                    .gap_3()
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(super::settings::heading(title).truncate()),
                    )
                    .child(
                        icon_button("add-machine-close", "close", "Close")
                            .tooltip(|_, cx| {
                                cx.new(|_| TextTooltip("Close (Escape)".into())).into()
                            })
                            .on_activate(cx, |this, window, cx| this.close_add_machine(window, cx)),
                    ),
            )
            .child(body)
            .child(
                row()
                    .flex_shrink_0()
                    .px(px(24.))
                    .py(px(12.))
                    .gap_3()
                    .justify_end()
                    .border_t_1()
                    .border_color(rgb(palette.border))
                    // The two saving buttons need the row at the narrow size.
                    .when(ready.is_none(), |el| {
                        el.child(
                            tag(
                                "add-machine-note",
                                if editing.is_some() {
                                    "Nothing changes until the machine answers."
                                } else {
                                    "Nothing is saved until the machine answers."
                                },
                                palette.subtle,
                            )
                            .flex_1()
                            .min_w_0(),
                        )
                    })
                    .child(buttons),
            );

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0., 0., 0., if palette.light { 0.25 } else { 0.45 }))
            .child(panel)
    }
}
