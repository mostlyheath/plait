//! What the palette can run, the sources that list it, and the overlay that
//! hosts a palette above the workspace.
//!
//! To list something new: add a `Command` variant, a function that returns its
//! `Item`s, and one line in `command_items`. The palette view is unchanged.

use super::{
    Plait,
    actions::{ACTIONS, KEY_LABELS, Place, is_shown},
    model_picker::{self, ModelPurpose, PickerStamp},
    palette::{Item, Options, Palette, PaletteEvent},
    settings::SettingsTab,
    theme::*,
};
use gpui::{prelude::*, *};
use plait_client::{
    automations::action_checks,
    host::{ModelChoice, harness::HarnessId},
};
use std::{collections::HashMap, time::Instant};

pub(super) enum Command {
    /// An application action, dispatched as its menu item or shortcut would be.
    Action(Box<dyn Action>),
    SwitchMachine(plait_client::machines::MachineId),
    OpenThread(String),
    SignIn(String),
    OpenProject(std::path::PathBuf),
    OpenRemoteProject(String),
    /// Show this folder of the remote machine in the open picker.
    BrowseRemote(std::path::PathBuf),
    NewThread(ModelChoice),
    /// A model chosen in the model picker. The picker's purpose gives it meaning.
    Model(ModelChoice),
    NamingModel {
        choice: ModelChoice,
        epoch: u64,
    },
    /// A model of a harness other than Pi, chosen in the model picker.
    HarnessModel(HarnessId, ModelChoice),
    /// Open Settings → New threads, where harnesses are listed.
    HarnessSettings,
    /// Check each harness again.
    RefreshHarnesses,
    /// Read the host's providers and keys again.
    ReloadProviders,
    /// Read the open project's Pi setup again.
    RefreshAgentSetup,
    /// Read the open project's Linear link and issues again.
    RefreshIssues,
    /// Link ~/.local/bin/plait to the installed Mac host release's bin/plait.
    InstallPlaitCli,
    /// Open Settings → New threads and set up a harness there, where its progress
    /// and any failure are shown.
    SetUpHarness(HarnessId),
    Thinking {
        thread_id: String,
        epoch: u64,
        level: plait_client::host::ThinkingLevel,
    },
    /// A thread's own approval mode; `None` follows the default.
    Approval {
        thread_id: String,
        mode: Option<plait_client::host::ApprovalMode>,
    },
    /// A harness's own permission mode, chosen from a Permissions menu.
    Permissions {
        mode: String,
        select: super::permissions::OnPermissions,
    },
    /// The new-thread draft's project, harness, and Pi approvals.
    DraftProject(std::path::PathBuf),
    DraftHarness(HarnessId),
    DraftApproval(Option<plait_client::host::ApprovalMode>),
    /// The machine the new-thread draft moves to, from its machine chip.
    DraftMachine(plait_client::machines::MachineId),
    /// The thinking level the draft's thread starts at.
    DraftThinking(plait_client::host::ThinkingLevel),
    /// The thinking level new threads start at.
    DefaultThinking(plait_client::host::ThinkingLevel),
    /// A checkout-relative path, from quick open.
    OpenFile(String),
    /// A local branch to switch to, from the branch picker.
    SwitchBranch(String),
    /// A new branch's name, as typed in the branch picker.
    CreateBranch(String),
    /// A thread to add the offered Linear issue to.
    IssueToThread(String),
    /// The workflow state to move the shown Linear issue to.
    IssueState(String),
    /// Open the automation creation form.
    NewAutomation,
    /// Open the automation creation form prefilled from a thread.
    MakeAutomationFromThread(String),
    /// Open the form to change the automation with this ID.
    EditAutomation(String),
    /// Ask to delete the automation with this ID; the open thread's header confirms.
    DeleteAutomation(String),
    /// Read the host's automations again.
    RefreshAutomations,
    /// Choices made from pickers inside the automation creation form.
    AutomationProject(std::path::PathBuf),
    AutomationDirectory(std::path::PathBuf),
    AutomationHarness(HarnessId),
    AutomationApproval(plait_client::host::ApprovalMode),
    AutomationThinking(plait_client::host::ThinkingLevel),
    /// A time, minute, date or time zone chosen or typed in the form's lists.
    AutomationSchedule(super::automation_form::ScheduleField, String),
}

impl Clone for Command {
    fn clone(&self) -> Self {
        match self {
            Self::SwitchMachine(id) => Self::SwitchMachine(id.clone()),
            Self::Action(action) => Self::Action(action.boxed_clone()),
            Self::OpenThread(id) => Self::OpenThread(id.clone()),
            Self::OpenFile(path) => Self::OpenFile(path.clone()),
            Self::SwitchBranch(name) => Self::SwitchBranch(name.clone()),
            Self::CreateBranch(name) => Self::CreateBranch(name.clone()),
            Self::IssueToThread(id) => Self::IssueToThread(id.clone()),
            Self::IssueState(id) => Self::IssueState(id.clone()),
            Self::SignIn(id) => Self::SignIn(id.clone()),
            Self::OpenProject(path) => Self::OpenProject(path.clone()),
            Self::OpenRemoteProject(path) => Self::OpenRemoteProject(path.clone()),
            Self::BrowseRemote(path) => Self::BrowseRemote(path.clone()),
            Self::NewThread(choice) => Self::NewThread(choice.clone()),
            Self::Model(choice) => Self::Model(choice.clone()),
            Self::NamingModel { choice, epoch } => Self::NamingModel {
                choice: choice.clone(),
                epoch: *epoch,
            },
            Self::HarnessModel(id, choice) => Self::HarnessModel(*id, choice.clone()),
            Self::HarnessSettings => Self::HarnessSettings,
            Self::RefreshHarnesses => Self::RefreshHarnesses,
            Self::ReloadProviders => Self::ReloadProviders,
            Self::RefreshAgentSetup => Self::RefreshAgentSetup,
            Self::RefreshIssues => Self::RefreshIssues,
            Self::InstallPlaitCli => Self::InstallPlaitCli,
            Self::SetUpHarness(id) => Self::SetUpHarness(*id),
            Self::Thinking {
                thread_id,
                epoch,
                level,
            } => Self::Thinking {
                thread_id: thread_id.clone(),
                epoch: *epoch,
                level: *level,
            },
            Self::Approval { thread_id, mode } => Self::Approval {
                thread_id: thread_id.clone(),
                mode: *mode,
            },
            Self::Permissions { mode, select } => Self::Permissions {
                mode: mode.clone(),
                select: select.clone(),
            },
            Self::DraftProject(path) => Self::DraftProject(path.clone()),
            Self::DraftHarness(id) => Self::DraftHarness(*id),
            Self::DraftApproval(mode) => Self::DraftApproval(*mode),
            Self::DraftMachine(id) => Self::DraftMachine(id.clone()),
            Self::DraftThinking(level) => Self::DraftThinking(*level),
            Self::DefaultThinking(level) => Self::DefaultThinking(*level),
            Self::NewAutomation => Self::NewAutomation,
            Self::MakeAutomationFromThread(id) => Self::MakeAutomationFromThread(id.clone()),
            Self::EditAutomation(id) => Self::EditAutomation(id.clone()),
            Self::DeleteAutomation(id) => Self::DeleteAutomation(id.clone()),
            Self::RefreshAutomations => Self::RefreshAutomations,
            Self::AutomationProject(path) => Self::AutomationProject(path.clone()),
            Self::AutomationDirectory(path) => Self::AutomationDirectory(path.clone()),
            Self::AutomationHarness(id) => Self::AutomationHarness(*id),
            Self::AutomationApproval(mode) => Self::AutomationApproval(*mode),
            Self::AutomationThinking(level) => Self::AutomationThinking(*level),
            Self::AutomationSchedule(field, value) => {
                Self::AutomationSchedule(*field, value.clone())
            }
        }
    }
}

/// The palette or picker shown above the workspace. One at a time.
pub(super) struct Overlay {
    pub palette: Entity<Palette>,
    /// What a chosen model is for. `None` is the command palette.
    pub purpose: Option<ModelPurpose>,
    /// Where keyboard focus was, to put it back on Escape.
    restore: Option<FocusHandle>,
    /// The host state a model picker's rows were built from.
    pub stamp: Option<PickerStamp>,
    /// Quick open: its rows fill in when the file list arrives.
    pub files_pending: bool,
    /// The branch picker: its rows fill in when the branches arrive.
    pub branches: bool,
    /// Present only for the command palette, which follows agent availability while open.
    agents_target: Option<bool>,
    _events: Subscription,
}

/// The shortcut that runs `action` from the workspace, as the menu shows it.
fn shortcut(action: &dyn Action, window: &Window) -> String {
    let Ok(context) = KeyContext::parse("Plait") else {
        return String::new();
    };
    window
        .highest_precedence_binding_for_action_in_context(action, context)
        .map(|binding| {
            binding
                .keystrokes()
                .iter()
                .map(|keystroke| keystroke.display(KEY_LABELS).to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

/// Every action in the table that has a menu item, with the shortcut it is
/// bound to now. The palette lists itself nowhere: it is already open.
fn action_items(view: &Plait, window: &Window) -> Vec<Item> {
    ACTIONS
        .iter()
        .filter(|action| {
            action.place != Place::Hidden
                && action.id != "palette.toggle"
                && (action.id != "view.agents" || view.has_agents_target())
                && (action.id != "view.graph" || view.graph_supported())
        })
        .map(|action| {
            let run = action.action();
            let hint = shortcut(run.as_ref(), window);
            let refusal = match action.id {
                "thread.pin" if !view.host.connection.has_thread_pins => {
                    Some("Update the host to pin threads.")
                }
                "thread.pin"
                    if !view.host.connection.connected
                        || view
                            .host
                            .thread
                            .selected
                            .as_deref()
                            .and_then(|id| view.thread_index(id))
                            .is_none_or(|index| {
                                view.host.connection.threads()[index].archived == Some(true)
                            }) =>
                {
                    Some("Open an unarchived thread first.")
                }
                "machine.reconnect" if !view.machine_offline() => Some("Available when offline."),
                "file.check_links"
                    if !view.workspace.file_viewer.rendered()
                        || view.selected_view() != super::Workspace::Files =>
                {
                    Some("Open a rendered Markdown file first.")
                }
                "pane.next" | "pane.previous" if view.overview.is_some() => {
                    Some("Close Every Thread to focus a pane.")
                }
                "pane.next" | "pane.previous" if view.settings_open || !view.panel_is_open() => {
                    Some("Open the panel first.")
                }
                _ => None,
            };
            // A Show switch says its state, as its menu item shows a check.
            let detail = if action.place == Place::Show {
                let state = if is_shown(action.id, view.preferences.value.shown()) {
                    "On"
                } else {
                    "Off"
                };
                format!("{} · Show · {state}", action.category)
            } else {
                refusal.unwrap_or(action.category).to_owned()
            };
            Item::new(
                format!("action:{}", action.id),
                action.title,
                Command::Action(run),
            )
            .enabled(refusal.is_none())
            .detail(detail)
            .section("Commands")
            .hint(hint)
        })
        .collect()
}

impl Plait {
    /// Threads of the open checkout, by title, with the Cmd-number that reaches each.
    fn thread_items(&self, cx: &App) -> Vec<Item> {
        let indices = self.filtered_threads(cx);
        let target = self.preferences.value.jump_target;
        let mut numbers = HashMap::new();
        for number in 1..=9 {
            if let Some(jump) = plait_client::navigation::jump(
                self.lists(),
                &self.state.projects,
                self.host.connection.threads(),
                &indices,
                target,
                number,
            ) {
                numbers.entry(jump.thread).or_insert(number);
            }
        }
        let threads = self
            .host
            .connection
            .threads()
            .iter()
            .enumerate()
            .filter(|(_, thread)| self.navigation.archived || thread.archived != Some(true));
        threads
            .map(|(index, thread)| {
                let model = model_picker::model_label(&thread.model);
                let item = Item::new(
                    format!("thread:{}", thread.id),
                    self.summary_title(thread),
                    Command::OpenThread(thread.id.clone()),
                )
                // The folder's path is last: two projects of one name are
                // told apart, and searched, by where they are.
                .detail(format!(
                    "{} · {} · {model} · {}",
                    plait_client::state::project_name(&thread.checkout),
                    plait_client::navigation::state_label(thread),
                    thread.checkout.display()
                ))
                .section("Threads")
                .glyph("thread", colors().violet)
                .hint(
                    numbers
                        .get(&index)
                        .map(|number| self.shortcut_label(&format!("jump.{number}")))
                        .unwrap_or_default(),
                );
                if self.host.thread.selected.as_ref() == Some(&thread.id) {
                    item.badge("Open", colors().subtle)
                } else {
                    item
                }
            })
            .collect()
    }

    /// "New thread with <model>" for each signed-in model.
    fn new_thread_items(&self) -> Vec<Item> {
        let Some(status) = self
            .host
            .connection
            .status
            .as_ref()
            .filter(|_| self.host.connection.connected)
        else {
            return Vec::new();
        };
        model_picker::usable_models(&status.models, &self.preferences.value)
            .into_iter()
            .map(|model| {
                let choice = model.choice();
                let label = model_picker::model_label(&choice);
                let default = status.default_model.as_ref() == Some(&choice);
                let item = Item::new(
                    format!("new-thread:{label}"),
                    format!("New thread with {}", model.name),
                    Command::NewThread(choice),
                )
                .detail(label)
                .section("New thread")
                .glyph("plus", colors().mint);
                if default {
                    item.badge("Default", colors().mint)
                } else {
                    item
                }
            })
            .collect()
    }

    /// Everything the command palette lists, in the order shown before typing.
    pub(super) fn command_items(&self, window: &Window, cx: &App) -> Vec<Item> {
        let mut items = self.thread_items(cx);
        for (i, machine) in self.preferences.value.machines.list().iter().enumerate() {
            items.push(
                Item::new(
                    format!("machine:{}", machine.id.as_str()),
                    format!("Switch to {}", machine.name),
                    Command::SwitchMachine(machine.id.clone()),
                )
                .section("Machines")
                .detail(super::machine_picker::address(&machine.transport))
                .hint(shortcut(
                    &super::machine_picker::MachineNumber(i + 1),
                    window,
                )),
            );
        }
        let mut preferences = self.lists().clone();
        preferences.hidden.clear();
        for project in plait_client::navigation::projects(
            self.host.connection.threads(),
            &preferences,
            &self.host.creation.checkout,
            &self.active_project().machines[0],
            self.host_is_local(),
        ) {
            items.push(
                Item::new(
                    format!("project:{}", project.checkout.display()),
                    project.name,
                    Command::OpenProject(project.checkout.clone()),
                )
                .detail(project.checkout.display().to_string())
                .section("Projects")
                .glyph("folder", colors().mint),
            );
        }
        items.extend(action_items(self, window));
        items.push(
            Item::new(
                "cli:install",
                "Install the plait command",
                Command::InstallPlaitCli,
            )
            .detail("Link ~/.local/bin/plait to the installed host release")
            .section("Commands"),
        );
        if self.automations.supported {
            items.push(
                Item::new("automation:new", "New automation…", Command::NewAutomation)
                    .detail("Create a scheduled automation on this machine")
                    .section("Automations")
                    .glyph("plus", colors().mint),
            );
            items.push(
                Item::new(
                    "automation:refresh",
                    "Refresh automations",
                    Command::RefreshAutomations,
                )
                .detail("Read this machine's automations again")
                .section("Automations")
                .glyph("refresh", colors().mint),
            );
            if let Some(thread_id) = &self.host.thread.selected {
                if let Some(open) = self.automations.by_thread(thread_id) {
                    let checks = action_checks(
                        open,
                        self.host.connection.connected,
                        self.automations.busy.is_some(),
                    );
                    items.push(
                        Item::new(
                            "automation:edit",
                            "Edit this automation…",
                            Command::EditAutomation(open.summary.id.clone()),
                        )
                        .enabled(checks.can_edit)
                        .detail(checks.edit_tip)
                        .section("Automations")
                        .glyph("clock", colors().mint),
                    );
                    items.push(
                        Item::new(
                            "automation:delete",
                            "Delete this automation…",
                            Command::DeleteAutomation(open.summary.id.clone()),
                        )
                        .enabled(checks.can_delete)
                        .detail(checks.delete_tip)
                        .section("Automations")
                        .glyph("close", colors().red),
                    );
                }
                let already = self.automations.by_thread(thread_id).is_some();
                items.push(
                    Item::new(
                        format!("automation:from-thread:{thread_id}"),
                        "Make automation from this thread",
                        Command::MakeAutomationFromThread(thread_id.clone()),
                    )
                    .enabled(!already)
                    .detail(if already {
                        "This thread is already an automation."
                    } else {
                        "Prefill a new automation from this thread"
                    })
                    .section("Automations")
                    .glyph("clock", colors().mint),
                );
            }
        }
        items.extend(self.new_thread_items());
        items.extend(
            self.providers
                .rows
                .iter()
                .filter(|provider| provider.sign_in.is_some())
                .map(|provider| {
                    Item::new(
                        format!("sign-in:{}", provider.id),
                        format!("Sign in to {}", provider.name),
                        Command::SignIn(provider.id.clone()),
                    )
                    .section("Providers")
                }),
        );
        // Settings → Providers has no Reload button unless the list failed to load.
        if self.host.connection.connected && !self.providers.unsupported {
            items.push(
                Item::new(
                    "providers-reload",
                    "Reload providers",
                    Command::ReloadProviders,
                )
                .enabled(!self.providers.busy)
                .detail("Read the host's providers and keys again")
                .section("Providers"),
            );
        }
        // Project settings has no Refresh button unless a read failed. The
        // palette cannot open over Settings, so this is listed from the
        // workspace; it reads the Pi setup of the project settings last
        // opened for, or the active project's.
        if self.host.connection.connected {
            items.push(
                Item::new(
                    "agent-setup-refresh",
                    "Refresh agent setup",
                    Command::RefreshAgentSetup,
                )
                .enabled(!self.project_agent().busy)
                .detail("Read this project's Pi skills, templates, and instructions again")
                .section("Project settings"),
            );
        }
        // The Linear issues view draws no Refresh unless its list failed to
        // load. A tab is part of the workspace, so the palette opens over it.
        if self.issues_visible() && self.host.connection.connected {
            items.push(
                Item::new("issues-refresh", "Refresh issues", Command::RefreshIssues)
                    .enabled(self.issues_refreshable())
                    .detail("Read this project's Linear issues again")
                    .section("Linear issues")
                    .glyph("refresh", colors().mint),
            );
        }
        items.extend(super::harnesses::setup_items(self.harness_rows()));
        if self.host.connection.connected && self.host.protocol() >= 4 {
            items.push(super::harnesses::refresh_item());
        }
        items
    }

    /// Cmd-K opens the palette, and closes it when it is already open.
    pub(super) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self
            .overlay
            .as_ref()
            .is_some_and(|overlay| overlay.purpose.is_none());
        self.close_overlay(true, window, cx);
        if open {
            return;
        }
        self.navigation.menu = None;
        let items = self.command_items(window, cx);
        let options = Options {
            name: "Command palette".into(),
            placeholder: "Search threads, commands, and models…".into(),
            empty: "Nothing to run yet.".into(),
            initial: None,
            mark: None,
            aside: None,
            note: None,
        };
        let palette = cx.new(|cx| Palette::new(options, items, window, cx));
        self.present(palette, None, window, cx);
        let target = self.has_agents_target();
        if let Some(overlay) = &mut self.overlay {
            overlay.agents_target = Some(target);
        }
    }

    pub(super) fn sync_agents_palette(
        &mut self,
        target: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(overlay) = &mut self.overlay
            && let Some(previous) = &mut overlay.agents_target
            && *previous != target
        {
            *previous = target;
            let palette = overlay.palette.clone();
            let items = self.command_items(window, cx);
            palette.update(cx, |p, cx| p.set_items(items, cx));
        }
    }

    /// Show `palette` above the workspace and give it the keyboard.
    pub(super) fn present(
        &mut self,
        palette: Entity<Palette>,
        purpose: Option<ModelPurpose>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.agents.menu.is_some() {
            self.close_agent_menu(window, cx);
        }
        self.close_overlay(true, window, cx);
        if let Some(anchor) = self.pending_anchor.take() {
            palette.update(cx, |palette, _| palette.anchor = Some(anchor));
        }
        let restore = window.focused(cx);
        let origin = self.machines.active.clone();
        let events = cx.subscribe_in(&palette, window, move |this, palette, event, window, cx| {
            this.on_palette_event(&origin, palette, event, window, cx);
        });
        window.focus(&palette.focus_handle(cx), cx);
        self.overlay = Some(Overlay {
            palette,
            purpose,
            restore,
            stamp: purpose.map(|_| self.picker_stamp()),
            files_pending: false,
            branches: false,
            agents_target: None,
            _events: events,
        });
        cx.notify();
    }

    /// Remove the overlay. `restore` returns focus to where it was.
    pub(super) fn close_overlay(
        &mut self,
        restore: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(overlay) = self.overlay.take() else {
            return;
        };
        if restore {
            // Shortcuts need a focused element inside the root view.
            window.focus(
                overlay
                    .restore
                    .as_ref()
                    .filter(|h| h.is_rendered(window))
                    .unwrap_or(&self.focus),
                cx,
            );
        }
        cx.notify();
    }

    /// A remark in the open overlay's footer, such as a failed save.
    pub(super) fn overlay_note(&mut self, note: Option<SharedString>, cx: &mut Context<Self>) {
        if let Some(overlay) = &self.overlay {
            overlay
                .palette
                .update(cx, |palette, cx| palette.set_note(note, cx));
        }
    }

    fn on_palette_event(
        &mut self,
        origin: &plait_client::machines::MachineId,
        palette: &Entity<Palette>,
        event: &PaletteEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A palette that was already replaced can still report a late blur.
        let Some(overlay) = self
            .overlay
            .as_ref()
            .filter(|open| open.palette == *palette && origin == &self.machines.active)
        else {
            return;
        };
        let purpose = overlay.purpose;
        match event {
            PaletteEvent::Dismiss { restore } => self.close_overlay(*restore, window, cx),
            PaletteEvent::Mark(Command::Model(choice)) => {
                self.toggle_favorite_model(HarnessId::Pi, choice, cx)
            }
            PaletteEvent::Mark(Command::HarnessModel(harness, choice)) => {
                self.toggle_favorite_model(*harness, choice, cx)
            }
            PaletteEvent::Mark(_) => {}
            // The picker stays open; its rows and footer report the save.
            PaletteEvent::Aside(Command::Model(choice)) => {
                self.choose_default_model(choice.clone(), window, cx)
            }
            PaletteEvent::Aside(_) => {}

            // Browsing a remote machine's folders keeps the picker open.
            PaletteEvent::Run(Command::BrowseRemote(path)) => {
                self.browse_remote((!path.as_os_str().is_empty()).then(|| path.clone()), cx)
            }
            PaletteEvent::Run(command) => {
                // Restore focus first, so an action runs where the user was.
                self.close_overlay(true, window, cx);
                self.run_command(origin, command.clone(), purpose, window, cx);
            }
        }
    }

    pub(super) fn run_command(
        &mut self,
        origin: &plait_client::machines::MachineId,
        command: Command,
        purpose: Option<ModelPurpose>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if origin != &self.machines.active {
            return;
        }
        match command {
            Command::SwitchMachine(id) => self.pick_machine(id, window, cx),
            Command::Action(action) => window.dispatch_action(action, cx),
            Command::SignIn(provider) => {
                self.show_settings(true, window, cx);
                self.settings_tab = SettingsTab::Providers;
                self.close_provider_form(cx);
                self.start_provider_sign_in(provider, cx);
            }
            Command::OpenThread(id) => {
                // The list can change while the palette is open.
                if self
                    .host
                    .connection
                    .threads()
                    .iter()
                    .any(|thread| thread.id == id)
                {
                    self.interaction = Some(Instant::now());
                    self.select_host_thread(id, window, cx);
                    self.focus_composer(window, cx);
                }
            }
            Command::OpenFile(path) => self.open_file_in_view(path.into(), window, cx),
            Command::SwitchBranch(name) => {
                self.branch_write(plait_client::git::WriteOp::SwitchBranch(name), window, cx)
            }
            Command::CreateBranch(name) => {
                self.branch_write(plait_client::git::WriteOp::CreateBranch(name), window, cx)
            }
            Command::DefaultThinking(level) => {
                let mut preferences = self.preferences.value.clone();
                preferences.default_thinking = Some(level);
                self.set_preferences(preferences, super::jump::PreferenceGroup::Models, cx);
            }
            Command::Thinking {
                thread_id,
                epoch,
                level,
            } => {
                if self.host.connection.epoch == epoch
                    && self.host.thread.selected.as_ref() == Some(&thread_id)
                {
                    self.configure_selected(None, Some(level), window, cx);
                }
            }
            Command::Approval { thread_id, mode } => {
                // The thread may have closed while the menu was open.
                if self
                    .host
                    .connection
                    .threads()
                    .iter()
                    .any(|thread| thread.id == thread_id)
                {
                    self.set_thread_approval(thread_id, mode, cx);
                }
            }
            Command::Permissions { mode, select } => select(self, mode, window, cx),
            Command::HarnessSettings => {
                self.show_settings(true, window, cx);
                self.settings_tab = SettingsTab::NewThreads;
                // The agents are the page's second item, below Defaults.
                self.settings_scroll.scroll_to_top_of_item(1);
            }
            Command::RefreshHarnesses => self.refresh_harnesses(cx),
            Command::ReloadProviders => {
                if !self.providers.busy {
                    self.load_providers(true, cx)
                }
            }
            Command::RefreshAgentSetup => {
                if self.host.connection.connected && !self.project_agent().busy {
                    self.refresh_project_agent(cx);
                }
            }
            Command::RefreshIssues => {
                if self.issues_visible() && self.issues_refreshable() {
                    self.refresh_issues(cx);
                }
            }
            Command::InstallPlaitCli => self.install_plait_command(cx),
            Command::SetUpHarness(id) => {
                // Set up first: opening Settings checks the list, and one
                // request runs at a time.
                // The list can change while the menu is open; a harness set
                // up meanwhile is not downloaded again.
                if self.harness_row(id).is_some_and(|row| row.setup) {
                    self.set_up_harness(id, cx);
                }
                self.show_settings(true, window, cx);
                self.settings_tab = SettingsTab::NewThreads;
                self.settings_scroll.scroll_to_top_of_item(1);
            }
            Command::DraftProject(path) => self.choose_draft_project(path, window, cx),
            Command::IssueToThread(id) => self.add_issue_to_thread(id, window, cx),
            Command::IssueState(id) => self.change_issue_state(&id, cx),
            Command::DraftHarness(id) => self.choose_draft_harness(id, cx),
            Command::DraftApproval(mode) => self.choose_draft_approval(mode, cx),
            Command::DraftMachine(id) => self.draft_on_machine(id, window, cx),
            Command::DraftThinking(level) => self.choose_draft_thinking(level, cx),
            Command::NewAutomation => self.open_automation_form(window, cx),
            Command::RefreshAutomations => self.refresh_automations(cx),
            // The palette was drawn earlier; the host may have changed since.
            Command::EditAutomation(id) => {
                if self.automation_allows(&id, |checks| checks.can_edit) {
                    self.open_automation_edit(id, window, cx)
                }
            }
            Command::DeleteAutomation(id) => {
                if self.automation_allows(&id, |checks| checks.can_delete) {
                    self.automations.set_confirm_delete(Some(id));
                    self.navigation.invalidate_rows();
                    cx.notify();
                }
            }
            Command::MakeAutomationFromThread(id) => {
                self.open_automation_form_from_thread(id, window, cx)
            }
            Command::AutomationProject(path) => self.choose_automation_project(path, cx),
            Command::AutomationDirectory(path) => self.choose_automation_directory(path, cx),
            Command::AutomationHarness(id) => self.choose_automation_harness(id, cx),
            Command::AutomationApproval(mode) => self.choose_automation_approval(mode, cx),
            Command::AutomationThinking(level) => self.choose_automation_thinking(level, cx),
            Command::AutomationSchedule(field, value) => {
                self.choose_automation_schedule(field, value, cx)
            }
            Command::HarnessModel(id, choice) => match purpose {
                Some(ModelPurpose::NewThread) => self.choose_draft_model(id, choice, cx),
                Some(ModelPurpose::ThreadModel) => self.choose_thread_model(choice, window, cx),
                Some(ModelPurpose::Automation) => self.choose_automation_model(id, choice, cx),
                _ => {}
            },
            // Handled while the picker stays open; reaching here means it closed first.
            Command::BrowseRemote(_) => {}
            Command::OpenRemoteProject(path) => {
                if !self.host_is_local() && super::valid_remote_path(&path) {
                    let path = std::path::PathBuf::from(path);
                    self.update_lists(|lists| lists.open(&path), cx);
                    self.rebuild_projects(cx);
                    self.change_checkout(path, window, cx);
                }
            }
            Command::OpenProject(path) => {
                if self.host.creation.pending_create.is_none() && !self.host.creation.creating {
                    self.change_checkout(path, window, cx);
                }
            }
            Command::NewThread(choice) => {
                self.open_draft(window, cx);
                self.choose_draft_harness(HarnessId::Pi, cx);
                self.choose_draft_model(HarnessId::Pi, choice, cx);
            }
            Command::NamingModel { choice, epoch } => self.choose_naming_model(choice, epoch, cx),
            Command::Model(choice) => match purpose {
                Some(ModelPurpose::NewThread) => self.choose_draft_model(HarnessId::Pi, choice, cx),
                Some(ModelPurpose::DefaultModel) => self.choose_default_model(choice, window, cx),
                Some(ModelPurpose::ThreadModel) => self.choose_thread_model(choice, window, cx),
                Some(ModelPurpose::Automation) => {
                    self.choose_automation_model(HarnessId::Pi, choice, cx)
                }
                Some(ModelPurpose::NamingModel) | None => {}
            },
        }
    }
}
