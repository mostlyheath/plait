//! Tab preferences are disposable; draft durability remains with the journal.
use super::Plait;
use gpui::*;
use plait_client::machines::MachineId;
use plait_client::{
    session::Journal,
    tabs::{
        self, CheckoutKey, TabId, TabTarget,
        bookmark::{BookmarkError, BookmarkRecord, ThreadBookmark},
        persistence::{self, RestoreContext, RestoreStatus, SavedWindow},
        storage,
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

/// Where this device's tabs for the connected machine are kept: a host that
/// keeps a workspace stores them for this device; otherwise a file on this Mac.
#[derive(Clone)]
pub(super) enum Target {
    File(PathBuf),
    Host {
        client: plait_client::host::Client,
        device: String,
        /// The device state revision last read or written, for compare-and-set.
        revision: Arc<AtomicU64>,
    },
}

/// The host keeps at most this much state per device; tabs over it are not saved.
const HOST_TABS_LIMIT: usize = 56_000;

#[derive(Default)]
pub(super) struct Persistence {
    /// Set once the connected host's tabs for this device have been read.
    pub host_loaded: bool,
    pub host_loading: bool,
    /// Advances when the window moves to another machine; older reads are dropped.
    pub host_generation: u64,
    pub target: Option<Target>,
    pub requested: bool,
    pub loaded: bool,
    pub restored: bool,
    pub writable: bool,
    pub edited: bool,
    pub path: Option<PathBuf>,
    pub bytes: Option<Vec<u8>>,
    pub window: Option<AnyWindowHandle>,
    save: Option<Task<()>>,
    error: Option<String>,
    gate: Arc<WriteGate>,
    /// The machine `gate` writes for, and the other machines' writers.
    gate_machine: plait_client::machines::MachineId,
    gates: std::collections::HashMap<plait_client::machines::MachineId, Arc<WriteGate>>,
}
#[derive(Default)]
pub(super) struct WriteGate {
    revision: AtomicU64,
    serial: Mutex<()>,
    last: Mutex<Option<Vec<u8>>>,
    /// The extended view this saver last stored, so unchanged views are not rewritten.
    view: Mutex<Option<(Vec<u8>, String)>>,
}
pub(super) struct SaveRequest {
    document: SavedWindow,
    active: Option<(TabId, ThreadBookmark)>,
    journal: Arc<Journal>,
    target: Target,
    gate: Arc<WriteGate>,
    revision: u64,
    /// The machine these tabs belong to, naming its unsaved copy on this Mac.
    machine: MachineId,
}

/// The journal record that keeps a machine's tab document (and so its commit
/// messages) when its host could not take it, until the host accepts a save.
pub(super) fn unsaved_tabs_record(machine: &MachineId) -> String {
    format!("unsaved-tabs-{}", machine.as_str())
}

#[cfg(test)]
impl Persistence {
    pub(super) fn save_revision(&self) -> u64 {
        self.gate.revision.load(Ordering::Acquire)
    }

    /// This machine's tab writer, to watch its revision after a switch.
    pub(super) fn tab_writer(&self) -> Arc<WriteGate> {
        self.gate.clone()
    }
}

#[cfg(test)]
impl WriteGate {
    pub(super) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}
#[derive(PartialEq, Eq)]
pub(super) struct TabRead {
    machine: MachineId,
    generation: u64,
}

impl Plait {
    pub(super) fn tab_read(&self) -> TabRead {
        TabRead {
            machine: self.machines.active.clone(),
            generation: self.tabs.persistence.host_generation,
        }
    }
}

impl SaveRequest {
    pub(super) fn write(mut self) -> Result<(), String> {
        let _guard = self
            .gate
            .serial
            .lock()
            .map_err(|_| "Tab writer is unavailable.")?;
        if self.revision != self.gate.revision.load(Ordering::Acquire) {
            return Ok(());
        }
        // Save drafts first when possible. A journal over its limit reports itself;
        // the tab file stays independent, and the decoder omits drafts not yet durable.
        let _ = self.journal.flush();
        let mut view = self
            .gate
            .view
            .lock()
            .map_err(|_| "Tab writer is unavailable.")?;
        let mut stored = None;
        if let Some((id, bookmark)) = self.active {
            let record = match BookmarkRecord::capture(&bookmark) {
                Ok(record) => record,
                Err(BookmarkError::NeedsStorage) => {
                    let bytes = tabs::bookmark::encode_extended(&bookmark)
                        .map_err(|_| "The current tab view could not be saved.")?;
                    let blob = match view.as_ref() {
                        Some((old, name)) if *old == bytes => name.clone(),
                        _ => {
                            let blob = super::tab_lifecycle::record_name("view");
                            self.journal.write_record_bytes(
                                &blob,
                                &bytes,
                                tabs::bookmark::EXTENDED_BOOKMARK_LIMIT,
                            )?;
                            blob
                        }
                    };
                    stored = Some((bytes, blob.clone()));
                    BookmarkRecord::stored(bookmark.view, blob)
                        .map_err(|_| "Invalid tab bookmark name.")?
                }
                Err(_) => {
                    return Err(
                        "The current tab view could not be saved; previous saved tabs are intact."
                            .into(),
                    );
                }
            };
            self.document
                .set_bookmark(id, record)
                .map_err(|_| "The current tab view could not be saved.")?;
        }
        let bytes = persistence::encode_document(&self.document)
            .map_err(|_| "Tab preferences exceed their limit; previous saved tabs are intact.")?;
        let mut last = self
            .gate
            .last
            .lock()
            .map_err(|_| "Tab writer is unavailable.")?;
        if last.as_ref() != Some(&bytes) {
            let unsaved = unsaved_tabs_record(&self.machine);
            match write_target(&self.target, &bytes) {
                Ok(()) => {
                    if matches!(self.target, Target::Host { .. }) {
                        let _ = self.journal.remove_record(&unsaved);
                    }
                }
                // A host that is unreachable (an SSH drop, say) must not lose what was
                // typed: keep the document on this Mac until the host takes a save.
                Err(error) if matches!(self.target, Target::Host { .. }) => {
                    // The host's copy is unknown now: the next save must reach it even if
                    // it matches the last one accepted, so the kept copy gets cleared.
                    *last = None;
                    return match self
                        .journal
                        .write_record_bytes(&unsaved, &bytes, HOST_TABS_LIMIT)
                    {
                        Ok(()) => Err(format!("{error} Kept on this Mac until the host is back.")),
                        Err(_) => Err(error),
                    };
                }
                Err(error) => return Err(error),
            }
            *last = Some(bytes);
        }
        // Only the record this saver wrote earlier is removed; restored and parked
        // views belong to the tabs that still name them.
        let retired = view
            .take()
            .map(|(_, name)| name)
            .filter(|name| stored.as_ref().is_none_or(|(_, blob)| blob != name));
        *view = stored;
        if let Some(name) = retired {
            let _ = self.journal.remove_record(&name);
        }
        Ok(())
    }
}

/// Stores the tab document. A host keeps it as this device's state; a write
/// that lost a race with another of this device's windows rereads and retries once.
fn write_target(target: &Target, bytes: &[u8]) -> Result<(), String> {
    use plait_client::host::device;
    let (client, device, revision) = match target {
        Target::File(path) => return storage::write(path, bytes),
        Target::Host {
            client,
            device,
            revision,
        } => (client, device, revision),
    };
    if bytes.len() > HOST_TABS_LIMIT {
        return Err("Too many tabs to keep on the host; previous saved tabs are intact.".into());
    }
    let saved = match device::set_field(
        client,
        device,
        revision.load(Ordering::Acquire),
        "tabs",
        bytes,
    ) {
        Err(error) if device::is_conflict(&error) => {
            let (current, _) =
                device::get_field(client, device, "tabs").map_err(|e| e.to_string())?;
            device::set_field(client, device, current, "tabs", bytes)
        }
        other => other,
    }
    .map_err(|e| format!("The host did not keep this device's tabs: {e}"))?;
    revision.store(saved, Ordering::Release);
    Ok(())
}

impl Plait {
    /// This device's stable ID on every host, made once.
    pub(super) fn device_id(&mut self, cx: &mut Context<Self>) -> String {
        if self.preferences.value.device_id.is_empty() {
            let mut preferences = self.preferences.value.clone();
            preferences.device_id = plait_client::host_state::request_id();
            self.set_preferences(preferences, super::jump::PreferenceGroup::View, cx);
        }
        self.preferences.value.device_id.clone()
    }

    /// Reads this device's tabs from a host that keeps them. The first time on
    /// this Mac's own host, the tabs saved on this Mac stand in for them.
    pub(super) fn load_host_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let device = self.device_id(cx);
        let client = self.host_client();
        let local = self.host_is_local();
        let request = self.tab_read();
        let journal = self.session.journal.clone();
        let unsaved = unsaved_tabs_record(&self.machines.active);
        let task = cx.background_executor().spawn({
            let client = client.clone();
            let device = device.clone();
            async move {
                let result = plait_client::host::device::get_field(&client, &device, "tabs");
                // Tabs this Mac couldn't hand to the host are newer than the host's copy.
                let kept = journal
                    .and_then(|journal| journal.read_record_bytes(&unsaved, HOST_TABS_LIMIT).ok())
                    .flatten();
                (result, kept)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let (result, kept) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.tab_read() != request {
                    return;
                }
                let resave = result.is_ok() && kept.is_some();
                let state = &mut this.tabs.persistence;
                state.host_loaded = true;
                state.host_loading = false;
                match result {
                    Ok((revision, tabs)) => {
                        if let Some(kept) = kept {
                            state.bytes = Some(kept);
                        } else if tabs.is_some() || !local {
                            state.bytes = tabs;
                        }
                        state.target = Some(Target::Host {
                            client,
                            device,
                            revision: Arc::new(AtomicU64::new(revision)),
                        });
                        state.writable = true;
                    }
                    // An older host keeps no device state: this Mac's file, or nothing for another machine.
                    Err(_) if local => {}
                    Err(_) => {
                        state.bytes = None;
                        state.writable = false;
                    }
                }
                this.try_restore_tabs(window, cx);
                // Hand the kept copy to the host now; success removes it from this Mac.
                if resave {
                    this.queue_tab_save(cx);
                }
            });
        })
        .detach();
    }

    /// Save this machine's tab document where it belongs, with this machine's
    /// writer. Runs while it is still selected, so its own drafts are listed.
    pub(super) fn flush_machine_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = self.flush_tab_preferences(Some(window), cx) {
            cx.background_executor()
                .spawn(async move {
                    let _ = request.write();
                })
                .detach();
        }
    }

    /// Another machine's tabs are its own: start empty until the new machine's
    /// tabs are read from its host. `flush_machine_tabs` saved these first.
    pub(super) fn switch_machine_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.model = tabs::WindowTabs::new(super::tabs::fresh_window_id());
        let state = &mut self.tabs.persistence;
        // Each machine's tab document has one writer and revision, reused when
        // the window returns to it: another machine's saves cannot make its
        // pending write stand down, and it never has two writers (#132).
        let previous = std::mem::take(&mut state.gate);
        state.gates.insert(state.gate_machine.clone(), previous);
        state.gate_machine = self.machines.active.clone();
        state.gate = state.gates.remove(&state.gate_machine).unwrap_or_default();
        state.host_generation += 1;
        state.host_loaded = false;
        state.host_loading = false;
        state.target = None;
        state.bytes = None;
        state.restored = false;
        state.edited = false;
        self.refresh_tab_rows();
        // An older local host keeps tabs in this Mac's file; read it again.
        self.load_tab_preferences(window, cx);
    }

    /// Whether the connected machine's tab store is known yet.
    fn tab_store_ready(&self) -> bool {
        use super::host_workspace::Source;
        match self.host_workspace.source {
            Source::Host(_) => self.tabs.persistence.host_loaded,
            Source::Legacy => true,
            // No stream was asked for, or it failed: this Mac's file.
            Source::Pending => !self.host_workspace_started() || self.host_workspace_failed(),
        }
    }

    pub(super) fn tab_save_input(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        // Scrollers consume bubbling events; capture before they do and save after settling.
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = owner.update(cx, |this, cx| this.queue_tab_save(cx));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    pub(super) fn load_tab_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.persistence.requested = true;
        self.tabs.persistence.window = Some(window.window_handle());
        self.tabs.persistence.path = None;
        self.tabs.persistence.writable = false;
        self.tabs.persistence.loaded = !self.host_is_local();
        if self.tabs.persistence.loaded {
            return;
        }
        let request = self.tab_read();
        let task = cx.background_executor().spawn(async move {
            let path = storage::default_path();
            let read = path.as_deref().map_or(Ok(None), storage::read);
            (path, read)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (path, read) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.apply_local_tab_read(request, path, read) {
                    this.try_restore_tabs(window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn apply_local_tab_read(
        &mut self,
        request: TabRead,
        path: Option<PathBuf>,
        read: Result<Option<Vec<u8>>, String>,
    ) -> bool {
        if self.tab_read() != request {
            return false;
        }
        let state = &mut self.tabs.persistence;
        state.loaded = true;
        state.path = path;
        if state.target.is_none() {
            state.writable = read.is_ok() && state.path.is_some();
        }
        if state.bytes.is_none() && !state.restored {
            state.bytes = read.ok().flatten();
        }
        true
    }

    /// Only the current machine's drafts can return as tabs here.
    pub(super) fn recoverable_tab_drafts(&self) -> Vec<TabTarget> {
        self.saved_drafts()
            .into_iter()
            .map(|(id, tab)| TabTarget::Draft {
                id,
                checkout: self.tab_checkout(tab.checkout.clone()),
            })
            .collect()
    }

    fn verified_tab_checkouts(&self) -> Vec<CheckoutKey> {
        let local = self
            .tabs
            .identity
            .checkouts
            .iter()
            .map(|(root, identity)| CheckoutKey {
                host: self.tabs.host.clone(),
                root: root.clone(),
                directory: Some(*identity),
            });
        let remote = self.tabs.identity.remote.iter().map(|root| CheckoutKey {
            host: self.tabs.host.clone(),
            root: root.clone(),
            directory: None,
        });
        local.chain(remote).collect()
    }

    pub(super) fn try_restore_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.tabs.persistence.requested
            || self.tabs.persistence.restored
            || !self.tabs.persistence.loaded
            || !self.tabs.identity.verified
            || !self.tab_identity_current()
            || !self.tabs.identity.catalog_ready
            || self.session.loading
            || self.session.data.is_none()
            || self.tabs.lifecycle.busy
            || !self.tab_store_ready()
        {
            return;
        }
        let drafts = self.recoverable_tab_drafts();
        let checkouts = self.verified_tab_checkouts();
        let awaiting_graph_probe =
            !cfg!(test) && self.host.connection.connected && self.graph.capability.is_none();
        let context = RestoreContext {
            graph_supported: awaiting_graph_probe || self.graph_supported(),
            host: &self.tabs.host,
            threads: self.host.connection.threads(),
            checkouts: &checkouts,
            drafts: &drafts,
            connection: self
                .host
                .connection
                .connected
                .then_some(self.host.connection.epoch),
        };
        let restored = self
            .tabs
            .persistence
            .bytes
            .as_deref()
            .map(|bytes| persistence::decode(bytes, super::tabs::fresh_window_id(), &context));
        if awaiting_graph_probe
            && restored.as_ref().is_some_and(|r| {
                r.window
                    .tabs()
                    .iter()
                    .any(|t| t.session().target().is_graph())
            })
        {
            return;
        }
        self.tabs.persistence.bytes = None;
        let connection = context.connection;
        self.tabs.persistence.restored = true;
        if let Some(restored) = restored {
            self.tabs.persistence.writable &= restored.status != RestoreStatus::UnknownVersion;
            self.session.restore_thread = None;
            if !self.tabs.persistence.edited {
                let covered = self.settings_open;
                self.tabs.model = restored.window;
                self.park_workspace(cx);
                self.tabs.lifecycle.presenting = true;
                if let Some(id) = self.tabs.model.active() {
                    let result = self.tabs.model.activate(id);
                    self.tab_error(result);
                }
                self.present_tab(window, cx);
                self.tabs.lifecycle.presenting = false;
                self.keep_beneath_settings(covered, window, cx);
            } else if self.tabs.model.active().is_some() {
                // Keep the person's early action in front while restoring the other tabs.
                let active = self.tabs.model.active();
                for tab in restored.window.tabs() {
                    let target = tab.session().target().clone();
                    let already_open = self
                        .tabs
                        .model
                        .tabs()
                        .iter()
                        .any(|old| old.session().target() == &target);
                    if !already_open && let Ok(id) = self.tabs.model.open(target, connection) {
                        let _ = self
                            .tabs
                            .model
                            .save_bookmark(id, tab.session().bookmark().clone());
                    }
                }
                if let Some(id) = active {
                    let _ = self.tabs.model.activate(id);
                }
                self.refresh_tab_rows();
            }
        } else if !self.tabs.persistence.edited {
            self.restore_thread_selection(window, cx);
        }
        // Closed drafts and legacy journals have no tab preference record. Keep
        // their text reachable even after the session-only reopen history expires.
        let active = self.tabs.model.active();
        let mut recovered = false;
        for target in drafts {
            if !checkouts.contains(target.checkout())
                || self
                    .tabs
                    .model
                    .tabs()
                    .iter()
                    .any(|tab| tab.session().target() == &target)
            {
                continue;
            }
            let TabTarget::Draft { id, checkout } = &target else {
                continue;
            };
            if !self
                .saved_draft(id, &checkout.root)
                .is_some_and(|tab| !plait_client::session::draft_is_empty(tab))
            {
                continue;
            }
            if self.tabs.model.open(target, connection).is_ok() {
                recovered = true;
            }
        }
        if let Some(active) = active {
            let _ = self.tabs.model.activate(active);
        }
        if recovered {
            let covered = self.settings_open;
            self.park_workspace(cx);
            self.tabs.lifecycle.presenting = true;
            self.present_tab(window, cx);
            self.tabs.lifecycle.presenting = false;
            self.keep_beneath_settings(covered, window, cx);
        }
        self.forget_unopened_empty_drafts(cx);
        self.queue_tab_save(cx);
        cx.notify();
    }

    /// Empty drafts are saved only so their open tabs return. Restore is the one
    /// point that knows which returned; drop the rest so they do not accumulate.
    fn forget_unopened_empty_drafts(&mut self, cx: &mut Context<Self>) {
        let mut kept: std::collections::HashSet<String> = self
            .tabs
            .model
            .tabs()
            .iter()
            .filter_map(|tab| match tab.session().target() {
                TabTarget::Draft { id, .. } => Some(id.clone()),
                TabTarget::Existing { .. }
                | TabTarget::Worktrees { .. }
                | TabTarget::Issues { .. }
                | TabTarget::Graph { .. } => None,
            })
            .collect();
        kept.extend(self.draft.id.clone());
        kept.extend(self.tabs.lifecycle.drafts.keys().cloned());
        // Empty-record cleanup, only in this machine's work, and only where the
        // stored record itself is empty.
        let machine = self.machines.active.clone();
        let unopened: Vec<String> = self
            .current_work()
            .map(|work| {
                work.drafts
                    .iter()
                    .filter(|(id, tab)| {
                        !kept.contains(*id) && plait_client::session::draft_is_empty(tab)
                    })
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .unwrap_or_default();
        if unopened.is_empty() {
            return;
        }
        let mut works = std::collections::BTreeMap::new();
        let work = super::saved_work::touch(&mut works, &self.saved_work.machines, &machine);
        for id in &unopened {
            work.discard_empty_draft(id);
        }
        self.store_machine_work(works);
        self.schedule_session_save(false, cx);
    }

    pub(super) fn tab_save_request(
        &self,
        window: Option<&Window>,
        cx: &App,
    ) -> Option<SaveRequest> {
        let state = &self.tabs.persistence;
        if !state.restored
            || !state.writable
            || !self.tabs.identity.verified
            || !self.tab_identity_current()
        {
            return None;
        }
        let drafts = self.recoverable_tab_drafts();
        let checkouts = self.verified_tab_checkouts();
        let context = RestoreContext {
            graph_supported: self.graph_supported(),
            host: &self.tabs.host,
            threads: self.host.connection.threads(),
            checkouts: &checkouts,
            drafts: &drafts,
            connection: self
                .host
                .connection
                .connected
                .then_some(self.host.connection.epoch),
        };
        Some(SaveRequest {
            document: persistence::capture(&self.tabs.model, &context),
            active: self
                .tabs
                .model
                .active()
                .filter(|_| !self.worktrees_visible() && !self.graph_visible())
                .map(|id| (id, self.capture_tab_bookmark(window, cx))),
            target: state
                .target
                .clone()
                .or_else(|| state.path.clone().map(Target::File))?,
            journal: self.session.journal.clone()?,
            gate: state.gate.clone(),
            revision: state.gate.revision.load(Ordering::Acquire),
            machine: self.machines.active.clone(),
        })
    }

    pub(super) fn queue_tab_save(&mut self, cx: &mut Context<Self>) {
        let state = &mut self.tabs.persistence;
        if !state.restored
            || !state.writable
            || !self.tabs.identity.verified
            || self.session.closing
        {
            return;
        }
        let Some(window) = state.window else {
            return;
        };
        let revision = state.gate.revision.fetch_add(1, Ordering::AcqRel) + 1;
        state.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let request = window
                .update(cx, |_, window, cx| {
                    this.update(cx, |this, cx| this.tab_save_request(Some(window), cx))
                })
                .ok()
                .and_then(Result::ok)
                .flatten();
            let Some(request) = request else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move { request.write() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if revision != this.tabs.persistence.gate.revision.load(Ordering::Acquire) {
                    return;
                }
                match result {
                    Err(error) => {
                        let note = format!("Tabs not saved: {error}");
                        this.tabs.persistence.error = Some(note.clone());
                        this.notice = Some(note);
                        cx.notify();
                    }
                    Ok(()) => {
                        if let Some(error) = this.tabs.persistence.error.take()
                            && this.notice.as_ref() == Some(&error)
                        {
                            this.notice = None;
                            cx.notify();
                        }
                    }
                }
            });
        }));
    }

    pub(super) fn flush_tab_preferences(
        &mut self,
        window: Option<&Window>,
        cx: &App,
    ) -> Option<SaveRequest> {
        self.tabs.persistence.save = None;
        self.tabs
            .persistence
            .gate
            .revision
            .fetch_add(1, Ordering::AcqRel);
        self.tab_save_request(window, cx)
    }
}
