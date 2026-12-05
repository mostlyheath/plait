//! Naming uses the host's provider catalog, independently of the coding harness.
use super::{
    Plait,
    commands::Command,
    model_picker::{self, ModelPurpose},
    palette::{Item, Options, Palette},
    settings,
    theme::*,
};
use gpui::{prelude::*, *};
use plait_client::host::{
    ModelChoice,
    thread_naming::{Request, Settings},
};

impl Plait {
    pub(super) fn sync_naming_settings(&mut self, cx: &mut Context<Self>) {
        self.naming.sync(self.host.connection.epoch);
        if !cfg!(test)
            && self.settings_open
            && self.host.connection.connected
            && self.naming.saved.is_none()
            && !self.naming.busy
            && self.naming.note.is_none()
        {
            self.load_naming_settings(cx);
        }
    }

    pub(super) fn load_naming_settings(&mut self, cx: &mut Context<Self>) {
        self.naming.sync(self.host.connection.epoch);
        if !self.host.connection.connected || self.naming.busy || cfg!(test) {
            return;
        }
        self.naming.busy = true;
        self.naming.note = None;
        let epoch = self.host.connection.epoch;
        self.settings_request(Request::GetThreadNaming, cx, move |this, result, _| {
            this.naming.complete(epoch, result);
        });
    }

    fn save_naming_settings(&mut self, value: Settings, cx: &mut Context<Self>) {
        if !self.host.connection.connected || self.naming.busy || self.naming.unsupported {
            return;
        }
        self.naming.sync(self.host.connection.epoch);
        self.naming.busy = true;
        self.naming.note = None;
        let epoch = self.host.connection.epoch;
        self.settings_request(
            Request::SetThreadNaming {
                enabled: value.enabled,
                model: value.model,
            },
            cx,
            move |this, result, _| {
                this.naming.complete(epoch, result);
            },
        );
    }

    pub(super) fn choose_naming_model(
        &mut self,
        choice: ModelChoice,
        epoch: u64,
        cx: &mut Context<Self>,
    ) {
        if epoch != self.host.connection.epoch || self.naming.saved.is_none() {
            return;
        }
        self.save_naming_settings(
            Settings {
                enabled: true,
                model: Some(choice),
            },
            cx,
        );
    }

    /// Signed-in models as naming choices, marking the saved one.
    pub(super) fn naming_items(&self) -> Vec<Item> {
        let Some(status) = self
            .host
            .connection
            .status
            .as_ref()
            .filter(|_| self.host.connection.connected)
        else {
            return Vec::new();
        };
        let selected = self
            .naming
            .saved
            .as_ref()
            .and_then(|value| value.model.as_ref());
        let epoch = self.host.connection.epoch;
        model_picker::picker_items(&status.models, &self.preferences.value, selected)
            .into_iter()
            .map(|mut item| {
                if let Command::Model(choice) = item.command {
                    item.command = Command::NamingModel { choice, epoch };
                }
                item.aside = None;
                item.marked = None;
                if item
                    .badge
                    .as_ref()
                    .is_some_and(|(label, _)| label == "Default")
                {
                    item.badge = Some(("Selected".into(), colors().mint));
                }
                item
            })
            .collect()
    }

    pub(super) fn open_naming_models(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.host.connection.connected || self.host.connection.status.is_none() {
            return;
        }
        let initial = self
            .naming
            .saved
            .as_ref()
            .and_then(|value| value.model.as_ref())
            .map(|model| format!("{}\u{1f}{}", model.provider, model.model_id).into());
        let purpose = Some(ModelPurpose::NamingModel);
        let options = Options {
            name: "Thread naming model".into(),
            placeholder: "Find a naming model…".into(),
            empty: self.picker_empty(purpose).into(),
            initial,
            mark: None,
            aside: None,
            note: Some(NAMING_PICKER_NOTE.into()),
        };
        let items = self.naming_items();
        let palette = cx.new(|cx| Palette::new(options, items, window, cx));
        // A purpose lets `sync_picker` rebuild the rows as the host changes.
        self.present(palette, purpose, window, cx);
    }

    /// The toggle and what is wrong with naming. The model is under Advanced.
    pub(super) fn naming_settings(&self, cx: &mut Context<Self>) -> Div {
        let saved = self.naming.saved.as_ref();
        let enabled = saved.is_some_and(|value| value.enabled);
        let model = saved.and_then(|value| value.model.as_ref());
        let available = model.is_none_or(|choice| self.host.available(Some(choice)));
        let can_edit = self.can_edit_naming();
        let reason = self.naming_reason();
        // What naming sends, on hover and to assistive technology.
        let tip = if can_edit { NAMING_PRIVACY } else { reason };
        let toggle = button("thread-naming-toggle", if enabled { "On" } else { "Off" })
            .aria_label(format!(
                "Automatic thread naming: {}",
                if enabled { "On" } else { "Off" }
            ))
            .aria_description(tip)
            .disabled(!can_edit)
            .tooltip(move |_, cx| {
                cx.new(|_| super::thread_controls::TextTooltip(tip.into()))
                    .into()
            })
            .on_activate(cx, |this, window, cx| {
                let Some(mut value) = this.naming.saved.clone() else {
                    return;
                };
                if value.model.is_none() {
                    this.open_naming_models(window, cx);
                } else {
                    value.enabled = !value.enabled;
                    this.save_naming_settings(value, cx);
                }
            });
        settings::card_section("Thread naming")
            .child(settings::card([settings::card_setting(
                "Automatic names",
                "Names a new thread from its first message.",
                toggle,
            )]))
            .when(self.naming.busy, |el| {
                el.child(tag(
                    "naming-busy",
                    "Loading or saving naming settings…",
                    colors().muted,
                ))
            })
            .when(!available && self.host.connection.connected, |el| {
                el.child(tag(
                    "naming-unavailable",
                    "The saved model is unavailable. Check Providers or choose another model.",
                    colors().amber,
                ))
            })
            .when_some(self.naming.note.as_ref(), |el, note| {
                el.child(tag("naming-note", note.clone(), colors().amber))
            })
            .when(
                self.naming.note.is_some() && !self.naming.unsupported,
                |el| {
                    el.child(
                        button("reload-naming-settings", "Reload naming settings")
                            .disabled(!self.host.connection.connected || self.naming.busy)
                            .on_activate(cx, |this, _, cx| this.load_naming_settings(cx)),
                    )
                },
            )
    }

    fn can_edit_naming(&self) -> bool {
        self.host.connection.connected
            && !self.naming.busy
            && !self.naming.unsupported
            && self.naming.saved.is_some()
    }

    fn naming_reason(&self) -> &'static str {
        if !self.host.connection.connected {
            "Connect to this host to change naming."
        } else if self.naming.unsupported {
            "Update this host to configure naming."
        } else {
            "Wait for naming settings to load or save."
        }
    }

    /// Advanced, in New threads: which model names threads.
    pub(super) fn naming_model_settings(&self, cx: &mut Context<Self>) -> Div {
        let model = self
            .naming
            .saved
            .as_ref()
            .and_then(|value| value.model.as_ref());
        let can_edit = self.can_edit_naming();
        let reason = self.naming_reason();
        let label = model.map_or_else(
            || "Choose model…".to_owned(),
            |choice| self.model_name(choice),
        );
        column()
            .gap_3()
            .child(settings::card_setting("Naming model", "Used for Pi, Codex, and Claude Code threads on this host. Add a local endpoint in Providers.",
                toned_button("choose-naming-model", "", Tone::Filled)
                    .aria_label(format!("Thread naming model: {label}"))
                    .max_w(px(280.)).gap_2()
                    .child(div().min_w_0().truncate().child(label))
                    .child(icon("down"))
                    .disabled(!can_edit)
                    .tooltip(move |_, cx| cx.new(|_| super::thread_controls::TextTooltip(if can_edit { "Choose a model and enable thread naming" } else { reason }.into())).into())
                    .on_activate(cx, |this, window, cx| this.open_naming_models(window, cx))))
            .when_some(model, |el, choice| el.child(tag("naming-model-id", model_picker::model_label(choice), colors().muted)))
    }
}

pub(super) const NAMING_PICKER_NOTE: &str =
    "Choosing a model enables naming for new threads on this host.";

/// What naming sends and what it does when it fails.
const NAMING_PRIVACY: &str = "Naming makes one extra model call. Only the first message text is sent, with no files, tools, or images. If naming fails, the prompt-based title stays; no other provider is used.";
