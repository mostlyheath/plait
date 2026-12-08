//! Settings → Machines: which machine's host this window works with. A remote
//! machine is reached with `ssh <destination> plait-host bridge`, using the
//! person's own SSH keys; Plait never asks for or keeps a password.
use super::{Plait, jump::PreferenceGroup, settings, text_field::TextField, theme::*};
use gpui::{prelude::*, *};
use plait_client::{
    host::{Client, build_cache},
    machines::{MachineId, Transport},
    remote::{
        ssh::{self, SshOptions},
        tailnet,
    },
};

/// A saved machine being renamed in its row.
pub(super) struct MachineRename {
    pub(super) id: MachineId,
    pub(super) field: Entity<TextField>,
    pub(super) error: Option<String>,
}

#[derive(Default)]
pub(super) struct MachinesUi {
    /// The Add machine sheet, while it is open.
    pub(super) add: Option<super::machine_add::AddMachine>,
    pub confirm_remove: Option<MachineId>,
    pub(super) rename: Option<MachineRename>,
    /// The machine being connected to, while its SSH link starts.
    pub connecting: Option<MachineId>,
    /// What happened last, and whether it was a failure.
    pub note: Option<(String, bool)>,
    /// The machine a failure note is about, so removing it removes the note.
    pub(super) note_for: Option<MachineId>,
    /// Counts reachability checks, so a late timer cannot end a newer one.
    pub(super) check_serial: u64,
    /// Counts failure notes, so an older timer cannot clear a newer one.
    pub(super) note_serial: u64,
    /// The machine the window's startup-restore notice is about.
    pub(super) restore_for: Option<MachineId>,
    pub failed_switch: Option<MachineId>,
    /// Why that switch failed, as the connection said.
    pub(super) failed_reason: Option<String>,
    /// The machine whose row is open to its details in the machine menu.
    pub(super) details: Option<MachineId>,
    pub cursor: Option<super::machine_picker::Choice>,
    pub trigger_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub picker_scroll: gpui::ScrollHandle,
    pub parked_creations: std::collections::HashMap<MachineId, super::admission::ParkedCreation>,
    forget_after_switch: Option<MachineId>,
    /// The thread to open on a machine once the window has moved to it:
    /// a card for another machine's thread was activated.
    pub(super) open_after_switch: Option<(MachineId, String)>,
    /// The draft to open on a machine once the window has moved to it.
    pub(super) draft_after_switch: Option<super::elsewhere::DraftWish>,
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
    /// The machine menu's search field, made each time the menu opens.
    pub(super) search: Option<Entity<TextField>>,
    /// What the other saved machines' hosts report, for the machine menu.
    pub(super) links: plait_client::machine_links::MachineLinks,
    /// False until launch is over, so no link competes with it.
    pub(super) links_allowed: bool,
    /// What a scene's machines answer, in place of a connection.
    #[cfg(test)]
    pub(super) test_link: Option<super::machine_links::TestLink>,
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

pub(super) fn probe_machine(transport: Transport) -> Result<Client, plait_client::host::Error> {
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

/// How long a failure about a machine stays, unless the machine is still
/// failing. A plain constant; the app has no shared one for passing notices.
const NOTE_SECONDS: u64 = 10;

impl MachinesUi {
    /// Clears the failure note `serial` made if it is still showing and no listed machine's current
    /// failure is behind it. Returns whether it cleared.
    pub(super) fn expire_note(&mut self, serial: u64) -> bool {
        let current = self.note_for.is_some() && self.note_for == self.failed_switch;
        if self.note_serial != serial || self.note.is_none() || current {
            return false;
        }
        self.note = None;
        self.note_for = None;
        true
    }

    // A retry can target the same ID as an older attempt.
    fn finish_attempt(&mut self, id: &MachineId, generation: u64) -> bool {
        if self.generation != generation || self.connecting.as_ref() != Some(id) {
            return false;
        }
        self.connecting = None;
        true
    }
}

pub(super) fn field(
    name: &'static str,
    placeholder: &'static str,
    cx: &mut Context<Plait>,
) -> Entity<TextField> {
    let input = cx.new(|cx| TextField::new(name, placeholder, cx));
    cx.observe(&input, |_, _, cx| cx.notify()).detach();
    input
}

/// Plain text between these URL runs keeps its original spacing and punctuation.
fn machine_link_runs(note: &str) -> Vec<std::ops::Range<usize>> {
    plait_client::markdown::Message::plain(note)
        .blocks
        .into_iter()
        .flat_map(|block| block.spans)
        .filter_map(|(range, style)| style.link.map(|_| range))
        .collect()
}

fn machine_note(note: String, failed: bool, cx: &mut Context<Plait>) -> Div {
    let ranges = machine_link_runs(&note);
    let color = if failed {
        colors().amber
    } else {
        colors().mint
    };
    let mut line = row().w_full().items_start().gap_2();
    let label = div()
        .flex_1()
        .min_w_0()
        .text_size(px(TYPE_META_SIZE))
        .text_color(rgb(color))
        .line_height(px(18.));
    if ranges.is_empty() {
        line = line.child(label.child(a11y_text("machines-note", note.clone())));
    } else {
        let style = super::markdown::highlight(&plait_client::markdown::Style {
            link: Some(0),
            ..Default::default()
        });
        let text = StyledText::new(note.clone())
            .with_highlights(ranges.iter().cloned().map(|r| (r, style)));
        let urls: Vec<_> = ranges.iter().map(|r| note[r.clone()].to_owned()).collect();
        line = line.child(label.child(super::a11y::linked_text(
            "machines-note",
            text,
            |element| element.on_click(ranges, move |index, _, cx| cx.open_url(&urls[index])),
        )));
    }
    line.when(failed, |el| {
        el.child(
            button("copy-machine-message", "Copy")
                .aria_label("Copy machine message")
                .on_activate(cx, move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(note.clone()))
                }),
        )
    })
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

    /// The tint the person gave this window's machine, as this theme draws
    /// it. `None` until they choose one.
    pub(super) fn machine_tint(&self) -> Option<u32> {
        let machine = self.preferences.value.machines.get(&self.machines.active)?;
        Some(machine.tint?.color(colors()))
    }

    /// How this window reaches its machine, in a word.
    pub(super) fn machine_reach(&self) -> plait_client::machine::Reach {
        use plait_client::{machine::Reach, machines::Transport};
        if self.host_is_local() {
            return Reach::ThisMac;
        }
        let machine = self.preferences.value.machines.get(&self.machines.active);
        match machine.map(|machine| &machine.transport) {
            Some(Transport::Tailnet { .. }) => Reach::Tailscale,
            Some(Transport::Ssh { .. }) => Reach::Ssh,
            Some(Transport::Local) | None => Reach::ThisMac,
        }
    }

    /// The window's link to its machine's host.
    pub(super) fn machine_link(&self) -> plait_client::machine::Link {
        use plait_client::machine::Link;
        if self.host.connection.connecting || self.machines.connecting.is_some() {
            Link::Connecting
        } else if self.host.connection.connected {
            Link::Connected
        } else {
            Link::Offline
        }
    }

    /// The machine's name with how it is reached and its link's state, for
    /// hover text and accessible names where only the name is drawn.
    pub(super) fn machine_summary(&self) -> String {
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
        plait_client::machine::summary(&self.machine_name(), &reach, self.machine_link())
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
        self.cancel_agent_reveal();
        self.connect_machine(id, false, window, cx);
    }

    pub(super) fn cancel_machine_switch(&mut self) {
        self.machines.generation += 1;
        self.machines.connecting = None;
        self.machines.forget_after_switch = None;
        self.machines.failed_switch = None;
        self.machines.failed_reason = None;
        self.machines.open_after_switch = None;
        self.machines.draft_after_switch = None;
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
        self.machines.restore_for = None;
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
                        this.machines.open_after_switch = None;
                        this.machines.draft_after_switch = None;
                        this.note_unreachable(&id, format!("Could not reach {name}. {error}"), cx);
                        if restoring {
                            this.machine_restore_notice =
                                Some(format!("Could not reach {name}. {error}"));
                            this.machines.restore_for = Some(id.clone());
                        } else {
                            this.machines.failed_switch = Some(id.clone());
                            this.machines.failed_reason = Some(error.to_string());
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

    /// Puts a name field in the machine's row. The entry is kept, so its
    /// drafts and tabs stay with it.
    pub(super) fn start_machine_rename(
        &mut self,
        id: MachineId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self
            .preferences
            .value
            .machines
            .get(&id)
            .filter(|machine| machine.transport != Transport::Local)
            .map(|machine| machine.name.clone())
        else {
            return;
        };
        let input = field("Machine name", "Name", cx);
        input.update(cx, |input, cx| input.set_text(&name, cx));
        window.focus(&input.focus_handle(cx), cx);
        self.machines.confirm_remove = None;
        self.machines.rename = Some(MachineRename {
            id,
            field: input,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn save_machine_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rename) = self.machines.rename.as_mut() else {
            return;
        };
        let name = rename.field.read(cx).text().trim().to_owned();
        let mut value = self.preferences.value.clone();
        if let Err(error) = value.machines.rename(&rename.id, name) {
            rename.error = Some(error);
            cx.notify();
            return;
        }
        self.machines.rename = None;
        self.set_preferences(value, PreferenceGroup::Machines, cx);
        window.focus(&self.settings_focus, cx);
        cx.notify();
    }

    pub(super) fn cancel_machine_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.machines.rename.take().is_some() {
            window.focus(&self.settings_focus, cx);
            cx.notify();
        }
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

    /// Says a machine could not be reached. The line clears after
    /// `NOTE_SECONDS` unless that machine is still failing, in which case its
    /// row keeps saying so until the next attempt.
    pub(super) fn note_unreachable(
        &mut self,
        id: &MachineId,
        text: String,
        cx: &mut Context<Self>,
    ) {
        self.machines.note_serial += 1;
        let serial = self.machines.note_serial;
        self.machines.note = Some((text, true));
        self.machines.note_for = Some(id.clone());
        let wait = cx
            .background_executor()
            .timer(std::time::Duration::from_secs(NOTE_SECONDS));
        cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |this, cx| {
                if this.machines.expire_note(serial) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Everything the Machines page says about `id`.
    fn forget_machine_messages(&mut self, id: &MachineId) {
        // A later passing note keeps a stale `note_for`; only failures are about a machine.
        if self.machines.note_for.as_ref() == Some(id)
            && self
                .machines
                .note
                .as_ref()
                .is_some_and(|(_, failed)| *failed)
        {
            self.machines.note = None;
            self.machines.note_for = None;
        }
        if self
            .machines
            .install
            .as_ref()
            .is_some_and(|state| &state.id == id)
        {
            self.machines.install = None;
        }
        if self
            .machines
            .update
            .as_ref()
            .is_some_and(|state| &state.id == id)
        {
            self.machines.update = None;
        }
        if self.machines.failed_switch.as_ref() == Some(id) {
            self.machines.failed_switch = None;
            self.machines.failed_reason = None;
        }
    }

    fn forget_machine(&mut self, id: &MachineId, cx: &mut Context<Self>) {
        let mut value = self.preferences.value.clone();
        if value.machines.remove(id).is_ok() {
            self.forget_machine_messages(id);
            if self.machines.restore_for.take().as_ref() == Some(id) {
                self.machine_restore_notice = None;
            }
            self.machines.parked_creations.remove(id);
            self.machines.confirm_remove = None;
            self.machines.rename = None;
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
        let mut block = column().gap_1();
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
                            .child(
                                tag(
                                    "machine-build-caches",
                                    format!("Build caches: {total}"),
                                    colors().text,
                                )
                                .font_weight(TYPE_MEDIUM)
                                .flex_1(),
                            )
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
                        .child(
                            tag(
                                "machine-build-caches",
                                format!("Build caches: {total}"),
                                colors().text,
                            )
                            .font_weight(TYPE_MEDIUM)
                            .flex_1(),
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
                    .child(
                        tag(
                            "machine-build-caches",
                            "Build caches: unavailable",
                            colors().text,
                        )
                        .font_weight(TYPE_MEDIUM)
                        .flex_1(),
                    )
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

    /// Gives a saved machine a tint, or takes it away.
    pub(super) fn set_machine_tint(
        &mut self,
        id: MachineId,
        tint: Option<plait_client::machine_tint::Tint>,
        cx: &mut Context<Self>,
    ) {
        let mut value = self.preferences.value.clone();
        if value.machines.set_tint(&id, tint).is_ok() {
            self.set_preferences(value, PreferenceGroup::Machines, cx);
        }
    }

    /// A machine's row menu: Rename, Edit connection and Remove for a saved
    /// remote machine, and the tint choices (None, then the eight swatches)
    /// for every machine. The chosen tint is named, so it is not told by
    /// colour alone.
    fn machine_menu_entries(
        &self,
        machine: &plait_client::machines::Machine,
        busy: bool,
    ) -> Vec<settings::MenuEntry> {
        use plait_client::machine_tint::Tint;
        use settings::MenuEntry;
        let name = machine.name.clone();
        let mut entries = Vec::new();
        if !matches!(machine.transport, Transport::Local) {
            let id = machine.id.clone();
            entries.push(
                MenuEntry::new("Rename…", move |this, window, cx| {
                    this.start_machine_rename(id.clone(), window, cx)
                })
                .aria(format!("Rename {name}…"))
                .enabled(!busy),
            );
            let id = machine.id.clone();
            entries.push(
                MenuEntry::new("Edit connection…", move |this, window, cx| {
                    this.open_edit_connection(id.clone(), window, cx)
                })
                .aria(format!("Edit the connection to {name}…"))
                .enabled(!busy),
            );
            let id = machine.id.clone();
            entries.push(
                MenuEntry::new("Remove…", move |this, _, cx| {
                    this.machines.build_cache.confirm_clear = false;
                    this.machines.confirm_remove = Some(id.clone());
                    cx.notify();
                })
                .aria(format!("Remove {name}…"))
                .enabled(!busy),
            );
        }
        for tint in std::iter::once(None).chain(Tint::ALL.into_iter().map(Some)) {
            let id = machine.id.clone();
            let label = tint.map_or("None", Tint::label);
            let current = tint == machine.tint;
            let mut entry = MenuEntry::new(format!("Tint: {label}"), move |this, _, cx| {
                this.set_machine_tint(id.clone(), tint, cx)
            })
            .aria(format!(
                "Tint for {name}: {label}{}",
                if current { ", current" } else { "" }
            ))
            .selected(current);
            if let Some(tint) = tint {
                entry = entry.swatch(tint.color(colors()));
            }
            entries.push(entry);
        }
        entries
    }

    pub(super) fn machine_settings(&self, cx: &mut Context<Self>) -> Div {
        let active = &self.machines.active;
        let busy = self.machines.connecting.is_some();
        let mut rows = Vec::new();
        for (index, machine) in self.preferences.value.machines.list().iter().enumerate() {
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
            let confirming = self.machines.confirm_remove.as_ref() == Some(&machine.id);
            let renaming = self
                .machines
                .rename
                .as_ref()
                .filter(|rename| rename.id == machine.id);
            let remove_id = machine.id.clone();
            let mut controls = row().relative().gap_1().items_center();
            if renaming.is_some() {
                controls = controls
                    .child(
                        toned_button(("machine-rename-save", index), "Save", Tone::Primary)
                            .aria_label(format!("Save the name of {}", machine.name))
                            .on_activate(cx, |this, window, cx| {
                                this.save_machine_rename(window, cx)
                            }),
                    )
                    .child(
                        button(("machine-rename-cancel", index), "Cancel")
                            .on_activate(cx, |this, window, cx| {
                                this.cancel_machine_rename(window, cx)
                            }),
                    );
            } else if confirming {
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
            }
            let owner = format!("settings:machine:{}", machine.id.as_str());
            let menu_open = self.navigation.menu.as_deref() == Some(owner.as_str());
            controls = controls.child(
                settings::row_actions_button(
                    ("machine-actions", index),
                    format!("Actions for {}", machine.name),
                    menu_open,
                )
                .on_activate(cx, {
                    let owner = owner.clone();
                    move |this, window, cx| {
                        this.open_settings_menu(owner.clone(), window, cx);
                        cx.stop_propagation();
                    }
                }),
            );
            controls = controls.when(menu_open, |el| {
                el.child(settings::menu_anchor(self.settings_menu(
                    owner.clone(),
                    Some(machine.name.clone()),
                    self.machine_menu_entries(
                        machine,
                        busy || self.machines.rename.is_some()
                            || self.machines.confirm_remove.is_some(),
                    ),
                    cx,
                )))
            });
            let tint_name = machine.tint.map(|tint| tint.label());
            let mut item = column().gap_1().child(
                row()
                    .id(("machine-row", index))
                    .gap_3()
                    .justify_between()
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(match renaming {
                                Some(rename) => div()
                                    .max_w(px(260.))
                                    .pb(px(4.))
                                    // Return saves the name, as the Save button does.
                                    .on_key_down(cx.listener(
                                        |this, event: &KeyDownEvent, window, cx| {
                                            if event.keystroke.key == "enter"
                                                && !event.keystroke.modifiers.modified()
                                            {
                                                this.save_machine_rename(window, cx);
                                                cx.stop_propagation();
                                            }
                                        },
                                    ))
                                    .child(rename.field.clone()),
                                // A tinted machine keeps its colour beside its name.
                                None => row()
                                    .gap(px(6.))
                                    .items_center()
                                    .when_some(machine.tint, |el, tint| {
                                        el.child(dot(tint.color(colors())))
                                    })
                                    .child(settings::setting_name(machine.name.clone())),
                            })
                            .child(tag(
                                ("machine-address", index),
                                {
                                    let mut line = address;
                                    if let Some(tint) = tint_name {
                                        line = format!("{line} · {tint} tint");
                                    }
                                    if in_use {
                                        line = format!("{line} · in use");
                                    }
                                    line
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
            if let Some(error) = renaming.and_then(|rename| rename.error.clone()) {
                item = item.child(
                    tag(
                        ("machine-rename-error-text", index),
                        error.clone(),
                        colors().red,
                    )
                    .id(("machine-rename-error", index))
                    .role(Role::Alert)
                    .aria_label(error)
                    .audited(),
                );
            }
            if confirming {
                item = item.child(
                    tag(
                        ("machine-remove-note", index),
                        "Plait forgets this machine. Its host and threads stay on that machine.",
                        colors().amber,
                    )
                    .line_height(px(18.)),
                );
            }
            rows.push(item);
        }
        let connecting = self.machines.connecting.as_ref().and_then(|id| {
            self.preferences
                .value
                .machines
                .get(id)
                .map(|m| m.name.clone())
        });
        let section = settings::card_section("Machines")
            .child(
                tag(
                    "machines-intro",
                    "Each window works with one machine's host. Switch machines from the menu at the top of the sidebar.",
                    colors().muted,
                )
                .line_height(px(18.)),
            )
            .child(settings::card(rows))
            .when_some(connecting, |el, name| {
                el.child(tag("machines-connecting", format!("Connecting to {name}…"), colors().muted))
            })
            .when_some(self.machines.note.clone(), |el, (note, failed)| {
                el.child(machine_note(note, failed, cx))
            })
            .children(self.install_panel(cx).map(|panel| settings::card([panel])))
            .children(self.update_panel(cx).map(|panel| settings::card([panel])))
            .child(
                row().child(
                    button("add-machine", "Add machine…")
                        .on_activate(cx, |this, window, cx| this.open_add_machine(window, cx)),
                ),
            );
        // Only a connected host that keeps build caches has anything to show.
        let caches =
            (self.host.connection.connected && self.host.connection.has_build_cache).then(|| {
                self.advanced(
                    settings::SettingsTab::Machines,
                    |this, cx| settings::card(this.build_cache_line(cx)),
                    cx,
                )
            });
        column().gap_4().child(section).children(caches)
    }
}

#[cfg(test)]
mod tests {
    use super::{MachineId, MachinesUi};

    #[test]
    fn machine_link_runs_exclude_sentence_punctuation() {
        let text = "Échec: (https://login.example/a). Try http://docs.example/a_(b).";
        let ranges = super::machine_link_runs(text);
        assert_eq!(ranges.len(), 2);
        assert_eq!(&text[..ranges[0].start], "Échec: (");
        assert_eq!(&text[ranges[0].clone()], "https://login.example/a");
        assert_eq!(&text[ranges[0].end..ranges[1].start], "). Try ");
        assert_eq!(&text[ranges[1].clone()], "http://docs.example/a_(b)");
        assert_eq!(&text[ranges[1].end..], ".");
        assert!(super::machine_link_runs("Use ssh://example or file:///local.").is_empty());
    }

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
