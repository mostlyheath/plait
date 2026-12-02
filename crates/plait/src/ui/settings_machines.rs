//! Settings → Machines: which machine's host this window works with. A remote
//! machine is reached with `ssh <destination> plait-host bridge`, using the
//! person's own SSH keys; Plait never asks for or keeps a password.
use super::{Plait, jump::PreferenceGroup, settings, text_field::TextField, theme::*};
use gpui::{prelude::*, *};
use plait_client::{
    host::{Client, build_cache},
    machines::{MachineId, Transport},
    remote::{
        ssh::{self, SshDestination, SshOptions},
        tailnet,
    },
};
use std::path::PathBuf;

pub(super) struct MachineForm {
    pub name: Entity<TextField>,
    pub destination: Entity<TextField>,
    pub port: Entity<TextField>,
    pub store: Entity<TextField>,
    pub error: Option<String>,
    pub tailnet: bool,
}

#[derive(Default)]
pub(super) struct MachinesUi {
    pub form: Option<MachineForm>,
    pub confirm_remove: Option<MachineId>,
    /// The machine being connected to, while its SSH link starts.
    pub connecting: Option<MachineId>,
    /// What happened last, and whether it was a failure.
    pub note: Option<(String, bool)>,
    pub failed_switch: Option<MachineId>,
    pub cursor: Option<super::machine_picker::Choice>,
    pub trigger_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub picker_scroll: gpui::ScrollHandle,
    pub parked_creations: std::collections::HashMap<MachineId, super::admission::ParkedCreation>,
    forget_after_switch: Option<MachineId>,
    generation: u64,
    /// The saved choice was applied once at launch.
    restored: bool,
    /// The next reconnect follows a link that was just made, so it need not
    /// make another. Every other reconnect to a remote machine starts one.
    pub(super) fresh_link: bool,
    /// The machine this window is connected to; this Mac until a switch.
    pub(super) active: MachineId,
    /// Installing Plait on a machine that lacks it, while that is offered.
    pub(super) install: Option<super::machine_install::MachineInstall>,
    pub(super) update: Option<super::machine_update::MachineUpdate>,
    pub(super) build_cache: build_cache::State,
}

// A window update may never run. Keep ownership until the current attempt claims it.
struct ProbeResult<T: Send + 'static> {
    value: Option<T>,
    executor: BackgroundExecutor,
}

impl<T: Send + 'static> ProbeResult<T> {
    fn claim(&mut self, machines: &mut MachinesUi, id: &MachineId, generation: u64) -> Option<T> {
        if machines.finish_attempt(id, generation) {
            self.value.take()
        } else {
            None
        }
    }
}

impl<T: Send + 'static> Drop for ProbeResult<T> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            self.executor.spawn(async move { drop(value) }).detach();
        }
    }
}

fn probe_machine(transport: Transport) -> Result<Client, plait_client::host::Error> {
    let client = match transport {
        Transport::Local => Client::local_or_unavailable(),
        Transport::Ssh {
            destination,
            port,
            store,
        } => Client::over_link(ssh::connect(
            &destination,
            SshOptions {
                port,
                store,
                ..Default::default()
            },
        )?),
        Transport::Tailnet { host, port } => Client::over_link(tailnet::connect(&host, port)?),
    };
    // Keep the old workspace until the destination answers a negotiated status.
    use plait_client::host::{Error, PROTOCOL_VERSION, Request, Status};
    let status: Status = client.request(&Request::Status {
        protocol_version: Some(PROTOCOL_VERSION),
    })?;
    if !(1..=PROTOCOL_VERSION).contains(&status.protocol_version) {
        return Err(Error::Protocol(
            "Unsupported host protocol. Update the host and desktop together.".into(),
        ));
    }
    Ok(client)
}

impl MachinesUi {
    // A retry can target the same ID as an older attempt.
    fn finish_attempt(&mut self, id: &MachineId, generation: u64) -> bool {
        if self.generation != generation || self.connecting.as_ref() != Some(id) {
            return false;
        }
        self.connecting = None;
        true
    }
}

fn field(
    name: &'static str,
    placeholder: &'static str,
    cx: &mut Context<Plait>,
) -> Entity<TextField> {
    let input = cx.new(|cx| TextField::new(name, placeholder, cx));
    cx.observe(&input, |_, _, cx| cx.notify()).detach();
    input
}

impl Plait {
    pub(super) fn selected_machine(&self) -> MachineId {
        let selected = &self.preferences.value.selected_machine;
        if self.preferences.value.machines.get(selected).is_some() {
            selected.clone()
        } else {
            MachineId::default()
        }
    }

    /// The machine this window is connected to, for headers. A remote host
    /// names itself; until it has, the name it was saved under is used.
    pub(super) fn machine_label(&self) -> String {
        if self.host_is_local() {
            return "This Mac".into();
        }
        if let Some(identity) = self.host_identity() {
            return identity.name.clone();
        }
        let id = self.selected_machine();
        match self.preferences.value.machines.get(&id) {
            Some(machine) => machine.name.clone(),
            None => "Another machine".into(),
        }
    }

    /// The window's title names its machine, so it is clear in the window
    /// list and the Dock which machine a window works on.
    pub(super) fn update_window_title(&self, window: &mut Window) {
        let title = plait_client::machine::window_title(&self.current_machine().name);
        window.set_window_title(&title);
    }

    /// The window's machine as its projects name it. Read from cached state,
    /// so drawing it asks the system for nothing.
    pub(super) fn machine_name(&self) -> String {
        self.active_project()
            .machines
            .first()
            .map_or_else(|| self.machine_label(), |machine| machine.name.clone())
            .replace(['\r', '\n'], " ")
    }

    /// The machine's name with how it is reached and its link's state, for
    /// hover text and accessible names where only the name is drawn.
    pub(super) fn machine_summary(&self) -> String {
        use plait_client::machine::Link;
        let reach = if self.host_is_local() {
            "This Mac".to_owned()
        } else {
            self.preferences
                .value
                .machines
                .get(&self.machines.active)
                .map_or_else(
                    || "Another machine".to_owned(),
                    |machine| super::machine_picker::address(&machine.transport),
                )
        };
        let link = if self.host.connection.connecting || self.machines.connecting.is_some() {
            Link::Connecting
        } else if self.host.connection.connected {
            Link::Connected
        } else {
            Link::Offline
        };
        plait_client::machine::summary(&self.machine_name(), &reach, link)
    }

    /// The connected machine, as projects and tabs name it.
    pub(super) fn current_machine(&self) -> plait_client::model::Machine {
        let local = self.host_is_local();
        plait_client::model::Machine {
            name: if local {
                plait_client::machine::local_name()
            } else {
                self.machine_label()
            },
            local,
        }
    }

    /// Applies the saved machine once, after preferences load. A remote one
    /// connects in the background; launch never waits for it.
    pub(super) fn restore_machine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.machines.restored || !self.preferences.loaded || cfg!(test) {
            return;
        }
        self.machines.restored = true;
        let id = self.selected_machine();
        if id != MachineId::default() {
            self.connect_machine(id, true, window, cx);
        }
    }

    pub(super) fn save_selected(&mut self, id: MachineId, cx: &mut Context<Self>) {
        let mut value = self.preferences.value.clone();
        value.selected_machine = id;
        self.set_preferences(value, PreferenceGroup::Machines, cx);
    }

    /// Switches the window to machine `id`. A remote machine connects over SSH
    /// off the UI thread; on failure the window stays where it was.
    pub(super) fn use_machine(
        &mut self,
        id: MachineId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.connect_machine(id, false, window, cx);
    }

    pub(super) fn cancel_machine_switch(&mut self) {
        self.machines.generation += 1;
        self.machines.connecting = None;
        self.machines.forget_after_switch = None;
        self.machines.failed_switch = None;
    }

    fn connect_machine(
        &mut self,
        id: MachineId,
        restoring: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(machine) = self.preferences.value.machines.get(&id).cloned() else {
            return;
        };
        let removal = if self.machines.failed_switch.as_ref() == Some(&id) {
            self.machines.forget_after_switch.take()
        } else {
            None
        };
        self.cancel_machine_switch();
        self.machines.forget_after_switch = removal;
        self.machine_restore_notice = None;
        let generation = self.machines.generation;
        self.machines.confirm_remove = None;
        self.machines.install = None;
        let local = machine.transport == Transport::Local;
        self.machines.connecting = Some(id.clone());
        self.machines.note = None;
        cx.notify();
        if cfg!(test) {
            return;
        }
        let executor = cx.background_executor().clone();
        let task = cx.background_executor().spawn(async move {
            ProbeResult {
                value: Some(probe_machine(machine.transport)),
                executor,
            }
        });
        let name = machine.name.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut probe = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                // A newer choice was made while this one connected.
                let Some(result) = probe.claim(&mut this.machines, &id, generation) else {
                    return;
                };
                match result {
                    Ok(client) => {
                        this.machines.update = None;
                        if this.machines.note.is_none() {
                            this.machines.note = Some((format!("Using {name}."), false));
                        }
                        this.finish_machine_switch(client, id, local, window, cx);
                    }
                    Err(error) => {
                        this.machines.note =
                            Some((format!("Could not reach {name}. {error}"), true));
                        if restoring {
                            this.machine_restore_notice =
                                Some(format!("Could not reach {name}. {error}"));
                        } else {
                            this.machines.failed_switch = Some(id.clone());
                            if !this.settings_open {
                                this.open_machine_picker(window, cx);
                            }
                        }
                        // Perhaps it answers but has no Plait yet: offer to install it.
                        if this.settings_open || restoring {
                            this.check_install(id.clone(), cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Called at the start of a reconnect. A remote machine needs a new link
    /// first: the old one may be dead. Returns whether the reconnect should wait
    /// for that link instead of going ahead.
    pub(super) fn relink_before_reconnect(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.machines.update.as_ref().is_some_and(|state| {
            state.id == self.machines.active
                && matches!(state.stage, super::machine_update::Stage::Updating)
        }) {
            return true;
        }
        if self.host_is_local() || std::mem::take(&mut self.machines.fresh_link) {
            return false;
        }
        if self.machines.connecting.is_none() {
            self.use_machine(self.selected_machine(), window, cx);
        }
        true
    }

    pub(super) fn open_machine_form(&mut self, cx: &mut Context<Self>) {
        self.machines.form = Some(MachineForm {
            name: field("Machine name", "workstation", cx),
            destination: field("SSH destination", "you@workstation", cx),
            port: field("SSH port", "22", cx),
            store: field("Plait store on that machine", "Default", cx),
            error: None,
            tailnet: false,
        });
        cx.notify();
    }

    fn add_machine(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.machines.form else {
            return;
        };
        let read = |field: &Entity<TextField>| field.read(cx).text().trim().to_owned();
        let (name, destination, port, store) = (
            read(&form.name),
            read(&form.destination),
            read(&form.port),
            read(&form.store),
        );
        let tailnet = form.tailnet;
        let transport = (|| {
            if tailnet {
                let port = if port.is_empty() {
                    7419
                } else {
                    port.parse::<u16>()
                        .ok()
                        .filter(|p| *p > 0)
                        .ok_or("The port is a number from 1 to 65535.")?
                };
                let transport = Transport::Tailnet {
                    host: destination,
                    port,
                };
                transport.validate()?;
                return Ok(transport);
            }
            let destination =
                SshDestination::new(destination).map_err(|error| error.to_string())?;
            let port = if port.is_empty() {
                None
            } else {
                Some(
                    port.parse::<u16>()
                        .ok()
                        .filter(|port| *port > 0)
                        .ok_or("The port is a number from 1 to 65535.")?,
                )
            };
            let store = if store.is_empty() {
                None
            } else {
                let path = PathBuf::from(&store);
                if !path.is_absolute() {
                    return Err("The store is an absolute path on that machine.".to_owned());
                }
                Some(path)
            };
            Ok::<_, String>(Transport::Ssh {
                destination,
                port,
                store,
            })
        })();
        let mut value = self.preferences.value.clone();
        let result = transport.and_then(|transport| value.machines.add(name, transport));
        match result {
            Ok(_) => {
                self.machines.form = None;
                self.machines.note = Some(("Machine added. Choose Use to connect.".into(), false));
                self.set_preferences(value, PreferenceGroup::Machines, cx);
            }
            Err(error) => {
                if let Some(form) = &mut self.machines.form {
                    form.error = Some(error);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn finish_machine_switch(
        &mut self,
        client: Client,
        id: MachineId,
        local: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_selected(id.clone(), cx);
        self.use_machine_client(client, id, local, window, cx);
        if let Some(old) = self.machines.forget_after_switch.take() {
            self.forget_machine(&old, cx);
        }
    }

    pub(super) fn remove_machine(
        &mut self,
        id: MachineId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Leave a machine before forgetting it.
        if self.machines.active == id {
            let Some(local) = self
                .preferences
                .value
                .machines
                .list()
                .iter()
                .find(|machine| machine.transport == Transport::Local)
            else {
                return;
            };
            self.use_machine(local.id.clone(), window, cx);
            self.machines.forget_after_switch = Some(id);
            return;
        }
        if self.machines.connecting.as_ref() == Some(&id) {
            self.cancel_machine_switch();
        }
        self.forget_machine(&id, cx);
    }

    fn forget_machine(&mut self, id: &MachineId, cx: &mut Context<Self>) {
        let mut value = self.preferences.value.clone();
        if value.machines.remove(id).is_ok() {
            self.machines.parked_creations.remove(id);
            self.machines.confirm_remove = None;
            self.set_preferences(value, PreferenceGroup::Machines, cx);
            // Tabs kept on this Mac for a machine that is gone have nowhere to return.
            if let Some(journal) = self.session.journal.clone() {
                let record = super::tab_persistence::unsaved_tabs_record(id);
                cx.background_executor()
                    .spawn(async move { journal.remove_record(&record) })
                    .detach();
            }
        }
        cx.notify();
    }

    fn machine_form(&self, cx: &mut Context<Self>) -> Div {
        let Some(form) = &self.machines.form else {
            return div();
        };
        let labelled = |label: &'static str, input: &Entity<TextField>| {
            column()
                .gap_1()
                .child(tag(
                    (
                        ElementId::from("machine-form-label"),
                        SharedString::from(label),
                    ),
                    label,
                    colors().muted,
                ))
                .child(input.clone())
        };
        column()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(colors().border))
            .child(
                row()
                    .gap_2()
                    .child(
                        button(
                            "machine-kind-ssh",
                            if form.tailnet { "SSH" } else { "SSH ✓" },
                        )
                        .on_activate(cx, |this, _, cx| {
                            if let Some(form) = &mut this.machines.form {
                                form.tailnet = false;
                            }
                            cx.notify();
                        }),
                    )
                    .child(
                        button(
                            "machine-kind-tailnet",
                            if form.tailnet {
                                "Tailnet ✓"
                            } else {
                                "Tailnet"
                            },
                        )
                        .on_activate(cx, |this, _, cx| {
                            if let Some(form) = &mut this.machines.form {
                                form.tailnet = true;
                            }
                            cx.notify();
                        }),
                    ),
            )
            .child(labelled("Name", &form.name))
            .child(labelled(
                if form.tailnet {
                    "Tailnet host"
                } else {
                    "SSH destination"
                },
                &form.destination,
            ))
            .child(labelled(
                if form.tailnet {
                    "Port (default 7419)"
                } else {
                    "Port (optional)"
                },
                &form.port,
            ))
            .when(!form.tailnet, |el| {
                el.child(labelled(
                    "Plait store on that machine (optional)",
                    &form.store,
                ))
            })
            .child(
                tag(
                    "machine-form-help",
                    if form.tailnet {
                        "On the host, allow your login and run plait-host serve --tailnet."
                    } else {
                        "Plait runs SSH with your own keys. The host needs plait-host run."
                    },
                    colors().subtle,
                )
                .line_height(px(18.)),
            )
            .when_some(form.error.clone(), |el, error| {
                el.child(tag("machine-form-error", error, colors().amber))
            })
            .child(
                row()
                    .gap_2()
                    .child(
                        toned_button("add-machine-save", "Add", Tone::Primary)
                            .on_activate(cx, |this, _, cx| this.add_machine(cx)),
                    )
                    .child(button("add-machine-cancel", "Cancel").on_activate(
                        cx,
                        |this, _, cx| {
                            this.machines.form = None;
                            cx.notify();
                        },
                    )),
            )
    }

    pub(super) fn sync_build_caches(&mut self, cx: &mut Context<Self>) {
        self.machines.build_cache.sync(self.host.connection.epoch);
        if !cfg!(test)
            && self.settings_open
            && self.settings_page == settings::SettingsPage::Application
            && self.settings_tab == settings::SettingsTab::Machines
            && self.host.connection.connected
            && self.host.connection.has_build_cache
            && self.machines.build_cache.status.is_none()
            && !self.machines.build_cache.busy
            && !self.machines.build_cache.clearing
            && self.machines.build_cache.note.is_none()
        {
            self.load_build_cache_status(cx);
        }
    }

    pub(super) fn refresh_build_caches(&mut self, cx: &mut Context<Self>) {
        self.machines.build_cache.sync(self.host.connection.epoch);
        if !cfg!(test)
            && self.host.connection.connected
            && self.host.connection.has_build_cache
            && !self.machines.build_cache.busy
            && !self.machines.build_cache.clearing
        {
            self.load_build_cache_status(cx);
        }
    }

    fn load_build_cache_status(&mut self, cx: &mut Context<Self>) {
        self.machines.build_cache.sync(self.host.connection.epoch);
        if !self.host.connection.connected
            || !self.host.connection.has_build_cache
            || self.machines.build_cache.busy
            || self.machines.build_cache.clearing
            || cfg!(test)
        {
            return;
        }
        self.machines.build_cache.busy = true;
        let epoch = self.host.connection.epoch;
        self.settings_request(
            build_cache::Request::BuildCacheStatus,
            cx,
            move |this, result, _| {
                this.machines.build_cache.complete_status(epoch, result);
            },
        );
    }

    fn clear_build_caches(&mut self, cx: &mut Context<Self>) {
        self.machines.build_cache.sync(self.host.connection.epoch);
        if !self.host.connection.connected
            || !self.host.connection.has_build_cache
            || self.machines.build_cache.clearing
        {
            return;
        }
        self.machines.build_cache.clearing = true;
        self.machines.build_cache.confirm_clear = false;
        self.machines.build_cache.note = None;
        if cfg!(test) {
            cx.notify();
            return;
        }
        let epoch = self.host.connection.epoch;
        self.settings_request(
            build_cache::Request::ClearBuildCaches,
            cx,
            move |this, result, _| {
                this.machines.build_cache.complete_clear(epoch, result);
            },
        );
        cx.notify();
    }

    fn build_cache_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.host.connection.connected || !self.host.connection.has_build_cache {
            return None;
        }
        let state = &self.machines.build_cache;
        let mut block = column().gap_1().pb_1();
        if let Some(status) = state.status.as_ref().filter(|status| !status.measuring) {
            let total = build_cache::format_bytes(status.total_bytes);
            let idle = build_cache::format_bytes(status.idle_bytes);
            let can_clear = status.idle_bytes > 0 && !state.clearing && !state.busy;
            if state.confirm_clear {
                let active_note = if status.active_count > 0 {
                    format!(
                        "Remove {idle} of idle thread build caches? Active threads ({}) are kept; cleared caches rebuild on demand.",
                        status.active_count
                    )
                } else {
                    format!(
                        "Remove {idle} of idle thread build caches? Active threads are kept; cleared caches rebuild on demand."
                    )
                };
                block = block
                    .child(
                        row()
                            .gap_2()
                            .child(tag(
                                "machine-build-caches",
                                format!("Build caches: {total}"),
                                colors().subtle,
                            ))
                            .child(
                                toned_button(
                                    "machine-build-caches-confirm",
                                    "Clear idle caches",
                                    Tone::Primary,
                                )
                                .h(px(22.))
                                .px(px(8.))
                                .on_activate(cx, |this, _, cx| this.clear_build_caches(cx)),
                            )
                            .child(
                                button("machine-build-caches-cancel", "Cancel")
                                    .h(px(22.))
                                    .px(px(8.))
                                    .on_activate(cx, |this, _, cx| {
                                        this.machines.build_cache.confirm_clear = false;
                                        cx.notify();
                                    }),
                            ),
                    )
                    .child(
                        tag(
                            "machine-build-caches-confirm-note",
                            active_note,
                            colors().amber,
                        )
                        .line_height(px(18.)),
                    );
            } else {
                let reason = if state.clearing {
                    "Clearing idle build caches…"
                } else if state.busy {
                    "Measuring build caches…"
                } else if status.active_count > 0 {
                    "Only active threads have build caches; wait for them to finish before clearing."
                } else {
                    "No idle build caches to clear."
                };
                block = block.child(
                    row()
                        .gap_1()
                        .child(tag(
                            "machine-build-caches",
                            format!("Build caches: {total}"),
                            colors().subtle,
                        ))
                        .child(
                            div()
                                .text_size(px(TYPE_META_SIZE))
                                .text_color(rgb(colors().subtle))
                                .child("·"),
                        )
                        .child(
                            button(
                                "machine-build-caches-clear",
                                if state.clearing {
                                    "Clearing…"
                                } else {
                                    "Clear"
                                },
                            )
                            .aria_label("Clear build caches")
                            .h(px(22.))
                            .px(px(8.))
                            .disabled(!can_clear)
                            .tooltip(move |_, cx| {
                                cx.new(|_| {
                                    super::thread_controls::TextTooltip(
                                        if can_clear {
                                            "Clear idle thread build caches"
                                        } else {
                                            reason
                                        }
                                        .into(),
                                    )
                                })
                                .into()
                            })
                            .when(can_clear, |el| {
                                el.on_activate(cx, |this, _, cx| {
                                    this.machines.confirm_remove = None;
                                    this.machines.build_cache.confirm_clear = true;
                                    cx.notify();
                                })
                            }),
                        ),
                );
            }
        } else if state.busy
            || state.status.as_ref().is_some_and(|status| status.measuring)
            || state.note.is_none()
        {
            block = block.child(tag(
                "machine-build-caches",
                "Build caches: measuring…",
                colors().subtle,
            ));
        } else {
            block = block.child(
                row()
                    .gap_2()
                    .child(tag(
                        "machine-build-caches",
                        "Build caches: unavailable",
                        colors().subtle,
                    ))
                    .child(
                        button("machine-build-caches-retry", "Retry")
                            .h(px(22.))
                            .px(px(8.))
                            .on_activate(cx, |this, _, cx| this.refresh_build_caches(cx)),
                    ),
            );
        }
        if let Some((note, failed)) = state.note.clone() {
            block = block.child(
                tag(
                    "machine-build-caches-note",
                    note,
                    if failed {
                        colors().amber
                    } else {
                        colors().mint
                    },
                )
                .line_height(px(18.)),
            );
        }
        Some(block)
    }

    pub(super) fn machine_settings(&self, cx: &mut Context<Self>) -> Div {
        let active = &self.machines.active;
        let busy = self.machines.connecting.is_some();
        let mut list = column().gap_1();
        for (index, machine) in self.preferences.value.machines.list().iter().enumerate() {
            let local = matches!(machine.transport, Transport::Local);
            let address = match &machine.transport {
                Transport::Local => "The host on this Mac".to_owned(),
                Transport::Ssh {
                    destination, port, ..
                } => match port {
                    Some(port) => format!("SSH {} · port {port}", destination.as_str()),
                    None => format!("SSH {}", destination.as_str()),
                },
                Transport::Tailnet { host, port } => format!("Tailnet {host}:{port}"),
            };
            let in_use = machine.id == *active;
            let connecting = self.machines.connecting.as_ref() == Some(&machine.id);
            let confirming = self.machines.confirm_remove.as_ref() == Some(&machine.id);
            let use_id = machine.id.clone();
            let remove_id = machine.id.clone();
            let confirm_id = machine.id.clone();
            let mut controls = row().gap_1();
            if confirming {
                controls = controls
                    .child(
                        toned_button(("machine-remove-confirm", index), "Remove", Tone::Primary)
                            .aria_label(format!("Remove {}", machine.name))
                            .on_activate(cx, move |this, window, cx| {
                                this.remove_machine(remove_id.clone(), window, cx)
                            }),
                    )
                    .child(
                        button(("machine-remove-cancel", index), "Cancel").on_activate(
                            cx,
                            |this, _, cx| {
                                this.machines.confirm_remove = None;
                                cx.notify();
                            },
                        ),
                    );
            } else {
                let usable = !connecting && (!in_use || busy);
                controls = controls.child(
                    button(
                        ("machine-use", index),
                        if connecting { "Connecting…" } else { "Use" },
                    )
                    .aria_label(format!("Use {}", machine.name))
                    .disabled(!usable)
                    .when(usable, |el| {
                        el.on_activate(cx, move |this, window, cx| {
                            this.use_machine(use_id.clone(), window, cx)
                        })
                    }),
                );
                if !local {
                    controls = controls.child(
                        button(("machine-remove", index), "Remove…")
                            .aria_label(format!("Remove {}…", machine.name))
                            .disabled(busy)
                            .when(!busy, |el| {
                                el.on_activate(cx, move |this, _, cx| {
                                    this.machines.build_cache.confirm_clear = false;
                                    this.machines.confirm_remove = Some(confirm_id.clone());
                                    cx.notify();
                                })
                            }),
                    );
                }
            }
            list = list.child(
                row()
                    .gap_3()
                    .py_2()
                    .justify_between()
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(13.)).child(machine.name.clone()))
                            .child(tag(
                                ("machine-address", index),
                                if in_use {
                                    format!("{address} · in use")
                                } else {
                                    address
                                },
                                if in_use {
                                    colors().mint
                                } else {
                                    colors().subtle
                                },
                            )),
                    )
                    .child(controls),
            );
            if confirming {
                list = list.child(
                    tag(
                        ("machine-remove-note", index),
                        "Plait forgets this machine. Its host and threads stay on that machine.",
                        colors().amber,
                    )
                    .line_height(px(18.)),
                );
            }
            if in_use {
                list = list.children(self.build_cache_line(cx));
            }
        }
        let connecting = self.machines.connecting.as_ref().and_then(|id| {
            self.preferences
                .value
                .machines
                .get(id)
                .map(|m| m.name.clone())
        });
        settings::section("Machines")
            .child(
                tag(
                    "machines-intro",
                    "Work on another machine through its Plait host: its projects, threads, Changes, History, and Files. Each window works with one machine; switch from the machine menu at the foot of the sidebar.",
                    colors().muted,
                )
                .line_height(px(18.)),
            )
            .child(list)
            .when_some(connecting, |el, name| {
                el.child(tag("machines-connecting", format!("Connecting to {name}…"), colors().muted))
            })
            .when_some(self.machines.note.clone(), |el, (note, failed)| {
                el.child(
                    tag("machines-note", note, if failed { colors().amber } else { colors().mint })
                        .line_height(px(18.)),
                )
            })
            .children(self.install_panel(cx))
            .children(self.update_panel(cx))
            .child(if self.machines.form.is_some() {
                self.machine_form(cx)
            } else {
                row().child(
                    button("add-machine", "Add machine…")
                        .on_activate(cx, |this, _, cx| this.open_machine_form(cx)),
                )
            })
    }

    #[cfg(test)]
    pub(super) fn open_machine_form_for_test(&mut self, cx: &mut Context<Self>) {
        self.open_machine_form(cx);
    }
    #[cfg(test)]
    pub(super) fn add_machine_for_test(&mut self, cx: &mut Context<Self>) {
        self.add_machine(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{MachineId, MachinesUi};

    #[test]
    fn machine_picker_closed_window_drops_probe_in_background() {
        check_unclaimed_probe(true);
    }

    #[test]
    fn machine_picker_superseded_result_is_dropped_in_background() {
        check_unclaimed_probe(false);
    }

    fn check_unclaimed_probe(close_window: bool) {
        struct Probe(gpui::BackgroundExecutor, std::sync::mpsc::Sender<bool>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.1.send(self.0.is_main_thread()).unwrap();
            }
        }
        let mut cx = gpui::TestAppContext::single();
        let window = cx.add_window(|_, _| gpui::EmptyView);
        if close_window {
            cx.update(|cx| window.update(cx, |_, w, _| w.remove_window()))
                .unwrap();
        }
        let executor = &cx.background_executor;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut result = super::ProbeResult {
            value: Some(Probe(executor.clone(), tx)),
            executor: executor.clone(),
        };
        let id = MachineId::default();
        let mut machines = MachinesUi {
            connecting: Some(id.clone()),
            generation: 2,
            ..Default::default()
        };
        let delivery =
            cx.update(|cx| window.update(cx, |_, _, _| result.claim(&mut machines, &id, 1)));
        assert_eq!(delivery.is_err(), close_window);
        assert!(delivery.ok().flatten().is_none());
        drop(result);
        cx.run_until_parked();
        assert!(!rx.try_recv().unwrap());
    }

    #[test]
    fn stale_result_cannot_clear_a_retry_or_finish_another_switch() {
        let target = MachineId::new("studio").unwrap();
        let mut ui = MachinesUi {
            connecting: Some(target.clone()),
            generation: 2,
            ..Default::default()
        };
        assert!(!ui.finish_attempt(&target, 1));
        assert!(!ui.finish_attempt(&MachineId::default(), 2));
        assert_eq!(ui.connecting.as_ref(), Some(&target));
        assert!(ui.finish_attempt(&target, 2));
        assert!(!ui.finish_attempt(&target, 2));
    }
}
