//! The application's Settings modal: six pages (New threads, Providers,
//! Machines, Keyboard, Editor, Appearance), with the host's connection line
//! only when it is not connected and one line at the foot for the build.
//! Only what applies to the whole app or host is here; a project's own settings have their own modal
//! (settings_project.rs), and a thread's are under its message box.

use super::{
    Plait,
    commands::Command,
    jump::PreferenceGroup,
    model_picker::{ModelPurpose, model_label},
    palette::{Item, Options, Palette},
    theme::*,
    thread_controls::TextTooltip,
};
use gpui::{prelude::*, *};
use std::collections::HashSet;

/// Which settings surface is open over the workspace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum SettingsPage {
    /// Settings (Cmd-comma): the whole app and host.
    #[default]
    Application,
    /// The active project's own settings, from its sidebar menu.
    Project,
}

/// The application page's tabs, in the order they are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum SettingsTab {
    /// Defaults, the agents that can run a thread, and thread naming.
    #[default]
    NewThreads,
    /// Model providers, and the host's Linear sign-in.
    Providers,
    /// Which machine's host this window works with.
    Machines,
    Keyboard,
    /// What Open in Editor and Open Terminal Here run.
    Editor,
    Appearance,
}

impl SettingsTab {
    pub(super) const ALL: [Self; 6] = [
        Self::NewThreads,
        Self::Providers,
        Self::Machines,
        Self::Keyboard,
        Self::Editor,
        Self::Appearance,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::NewThreads => "New threads",
            Self::Providers => "Providers",
            Self::Machines => "Machines",
            Self::Keyboard => "Keyboard",
            Self::Editor => "Editor",
            Self::Appearance => "Appearance",
        }
    }
}

/// Centered reading column for settings-style pages.
pub(super) fn page(id: &'static str) -> Stateful<Div> {
    column()
        .id(id)
        .overflow_y_scroll()
        .flex_1()
        .min_h_0()
        .w_full()
        .max_w(px(CONTENT_WIDTH))
        .mx_auto()
        .gap_4()
}

pub(super) fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(TYPE_HEADER_SIZE))
        .line_height(px(TYPE_HEADER_LINE))
        .text_color(rgb(colors().strong))
        .font_weight(TYPE_HEADER_WEIGHT)
        .child(text.into())
}

/// The workspace area around a settings page's column.
pub(super) fn framed(column: Div) -> Div {
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .px(px(32.))
        .pb_6()
        .child(column)
}

fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(TYPE_CONTROL_SIZE))
        .line_height(px(TYPE_CONTROL_LINE))
        .text_color(rgb(colors().muted))
        .child(text.into())
}

/// Project settings keeps its ruled sections.
pub(super) fn section(title: &'static str) -> Div {
    card_section(title)
        .gap_3()
        .pt_4()
        .border_t_1()
        .border_color(rgb(colors().border))
}

/// A section heading and its optional note precede the cards.
pub(super) fn card_section(title: &'static str) -> Div {
    column().flex_shrink_0().gap(px(6.)).child(
        div()
            .text_size(px(TYPE_ROW_SIZE))
            .line_height(px(TYPE_ROW_LINE))
            .font_weight(TYPE_MEDIUM)
            // Several section headings can appear in one accessibility tree.
            .child(a11y_text(
                (
                    ElementId::from("settings-section-heading"),
                    SharedString::from(title),
                ),
                title,
            )),
    )
}

const CARD_ROW: &str = "settings-card-row";

/// Give every logical row one inset and only neighbouring rows a dividing rule.
pub(super) fn card(rows: impl IntoIterator<Item = impl IntoElement>) -> Div {
    column()
        .flex_shrink_0()
        .rounded(px(10.))
        .bg(rgb(colors().panel))
        .border_1()
        .border_color(rgb(colors().border))
        .children(rows.into_iter().enumerate().map(|(index, content)| {
            column()
                .group(CARD_ROW)
                .flex_shrink_0()
                .min_h(px(52.))
                .justify_center()
                .px(px(14.))
                .py(px(9.))
                .when(index > 0, |row| {
                    row.border_t_1().border_color(rgb(colors().border))
                })
                .child(content)
        }))
}

pub(super) fn setting_name(name: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(TYPE_ROW_SIZE))
        .line_height(px(TYPE_ROW_LINE))
        .text_color(rgb(colors().text))
        .font_weight(TYPE_MEDIUM)
        .child(name.into())
}

type MenuAction = std::rc::Rc<dyn Fn(&mut Plait, &mut Window, &mut Context<Plait>)>;

/// One entry in a Settings row's `⋯` menu.
pub(super) struct MenuEntry {
    label: SharedString,
    aria: Option<String>,
    swatch: Option<u32>,
    selected: bool,
    enabled: bool,
    run: MenuAction,
}

impl MenuEntry {
    pub(super) fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Plait, &mut Window, &mut Context<Plait>) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            aria: None,
            swatch: None,
            selected: false,
            enabled: true,
            run: std::rc::Rc::new(run),
        }
    }

    pub(super) fn aria(mut self, name: impl Into<String>) -> Self {
        self.aria = Some(name.into());
        self
    }

    pub(super) fn swatch(mut self, color: u32) -> Self {
        self.swatch = Some(color);
        self
    }

    pub(super) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// The `⋯` button of a Settings row. It keeps its place always; it is only
/// invisible until the row (its `group`) is hovered, the button has keyboard
/// focus, or its menu is open.
pub(super) fn row_actions_button(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    open: bool,
) -> Control {
    icon_button(id, "more", name)
        .size(px(22.))
        .opacity(if open { 1. } else { 0. })
        .group_hover(CARD_ROW, |s| s.opacity(1.))
        .focus_visible(|s| focused_control(s).opacity(1.))
}

/// Where a row's menu hangs: under the `⋯` button, right edges aligned. The
/// row must be `relative`.
pub(super) fn menu_anchor(menu: AnyElement) -> Div {
    div().absolute().top(px(26.)).right_0().child(menu)
}

/// Whether the open row menu belongs to Settings.
pub(super) fn settings_menu_open(open: Option<&str>) -> bool {
    open.is_some_and(|owner| owner.starts_with("settings:"))
}

/// A setting: what it is and what it means on the left, its control on the right.
pub(super) fn setting(
    label: &'static str,
    detail: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    let name = div()
        .text_size(px(TYPE_CONTROL_SIZE))
        .text_color(rgb(colors().muted))
        .child(label);
    setting_row(name, setting_help().child(detail.into()), control, 4.).items_start()
}

pub(super) fn card_setting(
    label: &'static str,
    detail: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    let detail = detail.into();
    let help = setting_help()
        .id((ElementId::from("settings-help"), SharedString::from(label)))
        .truncate()
        .child(a11y_text("help", detail.clone()))
        .tooltip(move |_, cx| cx.new(|_| TextTooltip(detail.to_string())).into());
    setting_row(setting_name(label), help, control, 1.)
}

fn setting_help() -> Div {
    div()
        .text_size(px(TYPE_META_SIZE))
        .line_height(px(TYPE_META_LINE))
        .text_color(rgb(colors().subtle))
}

fn setting_row(name: Div, help: impl IntoElement, control: impl IntoElement, gap: f32) -> Div {
    row()
        .justify_between()
        .gap_4()
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(px(gap))
                .child(name)
                .child(help),
        )
        .child(control)
}

/// A state in words beside its dot, so the color is never the only signal.
fn state_line(id: impl Into<ElementId>, text: impl Into<SharedString>, tint: u32) -> Div {
    row()
        .items_start()
        .child(dot(tint).mt(px(5.)))
        // Long host errors wrap; they are never cut off.
        .child(tag(id, text, tint).flex_1().min_w_0().line_height(px(17.)))
}

/// The disclosure both Settings surfaces share: an `Advanced` toggle
/// with `body` below it while open.
pub(super) fn advanced_section(
    id: impl Into<ElementId>,
    open: bool,
    toggle_state: impl Fn(&mut Plait) + 'static,
    body: Option<Div>,
    cx: &mut Context<Plait>,
) -> Div {
    let toggle = button(id, "")
        .aria_label("Advanced")
        .aria_expanded(open)
        .gap(px(6.))
        .px(px(6.))
        .child(
            icon(if open { "down" } else { "right" })
                .size(px(11.))
                .text_color(rgb(colors().muted)),
        )
        .child("Advanced")
        .on_activate(cx, move |this, _, cx| {
            toggle_state(this);
            cx.notify();
        });
    column()
        .gap_3()
        .flex_shrink_0()
        .child(row().child(toggle))
        .children(body)
}

impl Plait {
    /// Opens a Settings row's menu. A shortcut being recorded would swallow
    /// the menu's keys, so it stops first.
    pub(super) fn open_settings_menu(
        &mut self,
        owner: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cancel_recording(cx);
        self.open_row_menu(owner, window, cx);
    }

    /// A Settings row's menu, built from the sidebar's row menu. Choosing an
    /// entry closes it and returns focus to the `⋯` button first, so an entry
    /// that moves focus (a field, a sheet) has the last word.
    pub(super) fn settings_menu(
        &self,
        owner: String,
        title: Option<String>,
        entries: Vec<MenuEntry>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Focus lands on the first entry that can be used.
        let first = entries.iter().position(|entry| entry.enabled).unwrap_or(0);
        let mut panel = self.row_menu_panel(owner, false, cx);
        if let Some(title) = title {
            panel = panel.child(tag("settings-menu-title", title, colors().strong).truncate());
        }
        for (index, entry) in entries.into_iter().enumerate() {
            let name = entry.aria.unwrap_or_else(|| entry.label.to_string());
            let mut item = toned_button(
                ("settings-menu-item", index),
                "",
                if entry.selected {
                    Tone::Selected
                } else {
                    Tone::Ghost
                },
            )
            .aria_label(name)
            .gap(px(8.))
            .when(index == first, |el| {
                el.when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                    el.track_focus(focus)
                })
            })
            .when_some(entry.swatch, |el, color| {
                el.child(
                    div()
                        .size(px(12.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(color)),
                )
            })
            .child(entry.label)
            .disabled(!entry.enabled);
            if entry.enabled {
                let run = entry.run;
                item = item.on_activate(cx, move |this, window, cx| {
                    this.dismiss_row_menu(window, cx);
                    run(this, window, cx);
                });
            }
            panel = panel.child(item);
        }
        super::navigation::anchored_row_menu(panel)
    }

    /// The connection line. A connected host is the normal state and says
    /// nothing here; the protocol number is in the foot line.
    fn host_status(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.host.connection.connected && !self.host.connection.connecting {
            return None;
        }
        let (label, tint) = if self.host.connection.connecting {
            (
                format!("Connecting to {}…", self.machine_label()),
                colors().muted,
            )
        } else {
            (
                format!("{} disconnected", self.machine_label()),
                colors().amber,
            )
        };
        Some(
            column()
                .gap_2()
                .flex_shrink_0()
                .px_3()
                .py_2()
                .rounded_lg()
                .border_1()
                .border_color(rgb(colors().border))
                .bg(rgb(colors().rail))
                .child(
                    row()
                        .justify_between()
                        .child(
                            row()
                                .child(dot(tint))
                                .child(tag("settings-host-status", label, tint)),
                        )
                        .child(
                            row()
                                .gap_1()
                                .child(
                                    button("open-setup-guide", "Setup and recovery guide")
                                        .on_activate(cx, |_, _, cx| {
                                            cx.open_url(
                                                "https://github.com/mostlyheath/plait/blob/main/docs/GUIDE.md",
                                            );
                                        }),
                                )
                                .child(
                                    toned_button("reconnect-host", "Reconnect", Tone::Filled)
                                        .disabled(self.host.connection.connecting)
                                        .when(!self.host.connection.connecting, |el| {
                                            el.on_activate(cx, |this, window, cx| {
                                                this.reconnect_host(window, cx)
                                            })
                                        }),
                                ),
                        ),
                )
                .children(self.server_setup_line(cx))
                .when_some(
                    self.host
                        .connection
                        .error
                        .clone()
                        .filter(|_| !self.server_setup_visible()),
                    |el, error| {
                        el.child(
                            div()
                                .text_size(px(12.))
                                .text_color(rgb(colors().red))
                                .child(a11y_text("settings-host-error", error)),
                        )
                    },
                )
                .child(note(
                    "The installed host normally starts at login; Reconnect does not restart it.",
                )),
        )
    }

    /// How much of the host's catalog can be used, counted from its reply.
    fn catalog_summary(&self) -> Option<String> {
        let models = &self.host.connection.status.as_ref()?.models;
        if models.is_empty() {
            return Some(
                "The host returned no models. The setup guide explains how to configure it.".into(),
            );
        }
        let signed_in = models.iter().filter(|model| model.authenticated);
        let usable = signed_in.clone().count();
        if usable == 0 {
            return Some("No model is signed in. Sign in below; its models become available as soon as the host confirms.".into());
        }
        let providers = |models: &mut dyn Iterator<Item = &plait_client::host::Model>| {
            models
                .map(|model| model.provider.as_str())
                .collect::<HashSet<_>>()
                .len()
        };
        Some(format!(
            "{usable} of {} models are signed in, from {} of {} providers.",
            models.len(),
            providers(&mut signed_in.clone()),
            providers(&mut models.iter()),
        ))
    }

    /// Settings → New threads: what a new thread starts with, the agents
    /// that can run it, how it is named, and under Advanced the rest.
    fn new_thread_settings(&self, cx: &mut Context<Self>) -> [Div; 4] {
        [
            card_section("Defaults")
                .child(tag(
                    "defaults-thread-note",
                    "Each thread can change these under its message box.",
                    colors().subtle,
                ))
                .child(card([
                    column().child(self.default_harness_setting(cx)).when_some(
                        self.preference_note(Some(PreferenceGroup::Agent)),
                        |el, note| el.child(tag("defaults-agent-note", note, colors().subtle)),
                    ),
                    self.default_model_setting(cx),
                    self.default_thinking_setting(cx),
                ])),
            self.harness_settings(cx),
            self.naming_settings(cx),
            self.advanced(
                SettingsTab::NewThreads,
                |this, cx| {
                    card(
                        std::iter::once(this.naming_model_settings(cx))
                            .chain(this.harness_path_settings(cx)),
                    )
                },
                cx,
            ),
        ]
    }

    /// Providers: how many models the host can use, then the sign-in routes.
    /// Authentication is said once, here.
    pub(super) fn catalog_settings(&self) -> Vec<Div> {
        let mut lines = Vec::new();
        if let Some(summary) = self.catalog_summary() {
            lines.push(tag("catalog-summary", summary, colors().subtle));
        }
        if let Some(note) = self.preference_note(Some(PreferenceGroup::Models)) {
            lines.push(tag(
                "catalog-preference-note",
                format!("Favorites and recent models: {note}"),
                colors().subtle,
            ));
        }
        lines
    }

    /// The default model. Choosing in the picker saves at once; the line
    /// beneath reports what the host answered.
    fn default_model_setting(&self, cx: &mut Context<Self>) -> Div {
        let saved = self
            .host
            .connection
            .status
            .as_ref()
            .and_then(|status| status.default_model.as_ref());
        let name = saved.map_or_else(
            || "No default model".to_owned(),
            |choice| self.model_name(choice),
        );
        let usable = saved.is_none_or(|choice| self.host.available(Some(choice)));
        let can_choose = self.host.connection.connected && !self.host.connection.saving;
        let control = toned_button("choose-default-model", "", Tone::Filled)
            .aria_label(format!(
                "Default model for new threads: {name}. Choose another…"
            ))
            .when_some(saved.map(model_label), |el, id| {
                el.aria_description(id.clone())
                    .tooltip(move |_, cx| cx.new(|_| TextTooltip(id.clone())).into())
            })
            .gap_2()
            .max_w(px(320.))
            .child(div().min_w_0().truncate().child(name))
            .child(icon("down").text_color(rgb(colors().faint)))
            .disabled(!can_choose)
            .when(can_choose, |el| {
                el.on_activate(cx, |this, window, cx| {
                    this.open_model_picker(ModelPurpose::DefaultModel, window, cx)
                })
            });
        column()
            .gap_3()
            .child(card_setting(
                "Model",
                "Existing threads keep their own.",
                control,
            ))
            .when(!usable && self.host.connection.connected, |el| {
                el.child(state_line(
                    "default-model-unusable",
                    "The saved default is not signed in on this host. New threads ask for a model until it is.",
                    colors().amber,
                ))
            })
            .when_some(self.default_model_state(), |el, (state, tint)| {
                el.child(state_line("default-model-state", state, tint))
            })
    }

    /// Saved on this desktop and sent with each new thread. The host picks the
    /// nearest level the thread's model offers, so one setting fits all models.
    fn default_thinking_setting(&self, cx: &mut Context<Self>) -> Div {
        let level = self.preferences.value.default_thinking();
        let detail = if self.host.connection.connected && self.host.protocol() < 3 {
            "This host starts every thread with thinking off. Update the host to use this setting."
        } else {
            "Or the closest level the model offers."
        };
        let control = toned_button("choose-default-thinking", "", Tone::Filled)
            .aria_label(format!(
                "Default thinking for new threads: {}. Choose another…",
                level.label()
            ))
            .gap_2()
            .child(level.label())
            .child(icon("down").text_color(rgb(colors().faint)))
            .on_activate(cx, |this, window, cx| {
                this.open_default_thinking(window, cx)
            });
        card_setting("Thinking", detail, control)
    }

    fn open_default_thinking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.preferences.value.default_thinking();
        let items = plait_client::host::ThinkingLevel::ALL
            .iter()
            .map(|level| {
                Item::new(
                    format!("default-thinking-{level:?}"),
                    level.label(),
                    Command::DefaultThinking(*level),
                )
            })
            .collect();
        let palette = cx.new(|cx| {
            Palette::new(
                Options {
                    name: "Default thinking level".into(),
                    placeholder: "Choose the level new threads start at…".into(),
                    empty: "No levels match.".into(),
                    // Start on the saved level, so Return keeps it.
                    initial: Some(format!("default-thinking-{current:?}").into()),
                    mark: None,
                    aside: None,
                    note: Some("Existing threads keep their own level.".into()),
                },
                items,
                window,
                cx,
            )
            .picker()
        });
        self.present(palette, None, window, cx);
    }

    /// Both modal bodies share one content width; the modal owns their header.
    pub(super) fn settings_column(&self, title: Option<AnyElement>) -> Div {
        column()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(CONTENT_WIDTH))
            .mx_auto()
            .gap_3()
            .children(title)
            .when_some(self.preference_note(None), |el, note| {
                el.child(state_line(
                    "settings-preference-note",
                    format!("Desktop preferences: {note}"),
                    colors().amber,
                ))
            })
    }

    fn settings_tabs(&self, cx: &mut Context<Self>) -> Div {
        let mut tabs = row().gap_1().flex_wrap();
        for tab in SettingsTab::ALL {
            let selected = self.settings_tab == tab;
            tabs = tabs.child(
                toned_button(
                    ("settings-section", tab as usize),
                    tab.label(),
                    if selected {
                        Tone::Selected
                    } else {
                        Tone::Ghost
                    },
                )
                .role(Role::Tab)
                .aria_selected(selected)
                .on_activate(cx, move |this, _, cx| {
                    this.cancel_recording(cx);
                    this.cancel_harness_path();
                    if tab != SettingsTab::Providers {
                        this.close_provider_form(cx);
                    }
                    if tab != SettingsTab::Machines {
                        this.machines.build_cache.confirm_clear = false;
                    }
                    this.settings_tab = tab;
                    if tab == SettingsTab::Machines {
                        this.refresh_build_caches(cx);
                    }
                    this.settings_scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }),
            );
        }
        tabs
    }

    pub(super) fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut page = page("settings-page")
            .gap(px(20.))
            .track_scroll(&self.settings_scroll);
        page = match self.settings_tab {
            // Items of the page, so a route to the agents can scroll to the second.
            SettingsTab::NewThreads => page.children(self.new_thread_settings(cx)),
            // Linear is its own item of the page, so a route to it can scroll there.
            SettingsTab::Providers => page
                .child(self.provider_settings(cx))
                .when(!self.provider_form_only(), |el| {
                    el.child(self.linear_settings(cx))
                }),
            SettingsTab::Machines => page.child(self.machine_settings(cx)),
            SettingsTab::Keyboard => page.child(self.keyboard_settings(cx)),
            SettingsTab::Editor => page.child(self.editor_settings(cx)),
            SettingsTab::Appearance => page.child(self.view_settings(cx)),
        };
        framed(
            self.settings_column(None)
                .children(self.host_status(cx))
                .child(self.settings_tabs(cx))
                .child(page)
                .child(self.settings_foot(cx)),
        )
    }

    /// Whether Providers shows only a sign-in or endpoint form.
    fn provider_form_only(&self) -> bool {
        self.providers.form.is_some() && self.harness_flow().is_none()
    }

    /// The one line at the foot of every page: the build, the host's protocol
    /// while connected, the notices, and the update check.
    fn settings_foot(&self, cx: &mut Context<Self>) -> Div {
        let revision = option_env!("PLAIT_BUILD_REVISION").unwrap_or("source build");
        let built = option_env!("PLAIT_BUILD_TIME")
            .map(|time| format!(" · built {time}"))
            .unwrap_or_default();
        let protocol = if self.host.connection.connected {
            format!(" · protocol {}", self.host.protocol())
        } else {
            String::new()
        };
        row()
            .flex_shrink_0()
            .flex_wrap()
            .justify_between()
            .gap_x_4()
            .child(tag(
                "about-desktop-version",
                format!(
                    "Desktop {} · {revision}{built}{protocol}",
                    env!("CARGO_PKG_VERSION")
                ),
                colors().subtle,
            ))
            .child(
                row()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        button("third-party-notices", "Third-party notices")
                            .on_activate(cx, |this, window, cx| this.open_notices(window, cx)),
                    )
                    .child(self.update_controls(cx)),
            )
    }

    /// Whether `tab`'s Advanced section is open. Never saved.
    fn advanced_open(&self, tab: SettingsTab) -> bool {
        self.settings_advanced.contains(&tab)
            // A path being typed is never folded out of sight.
            || (tab == SettingsTab::NewThreads && self.harness_path_open())
    }

    /// `Advanced` at the foot of a page: closed every time Settings opens, and
    /// the only thing it changes when opened is what is below it.
    pub(super) fn advanced(
        &self,
        tab: SettingsTab,
        body: impl FnOnce(&Self, &mut Context<Self>) -> Div,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.advanced_open(tab);
        let body = open.then(|| body(self, cx));
        advanced_section(
            ("settings-advanced", tab as usize),
            open,
            move |this| {
                if open {
                    this.settings_advanced.remove(&tab);
                    // What is folded away cannot stay half-done.
                    match tab {
                        SettingsTab::NewThreads => this.cancel_harness_path(),
                        SettingsTab::Machines => this.machines.build_cache.confirm_clear = false,
                        _ => {}
                    }
                } else {
                    this.settings_advanced.insert(tab);
                }
            },
            body,
            cx,
        )
    }

    fn open_notices(&self, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.background_executor().spawn(async {
            crate::update::setup::running_bundle()
                .map(|bundle| bundle.join("Contents/Resources/THIRD_PARTY_NOTICES.txt"))
                .filter(|file| file.is_file())
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = task.await;
            let _ = this.update_in(cx, |_, window, cx| {
                if let Some(path) = path {
                    cx.open_with_system(&path);
                } else {
                    let _answer = window.prompt(
                        PromptLevel::Info,
                        "Third-party notices are available in the packaged app.",
                        None,
                        &["OK"],
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// Settings → Appearance. Whether changed files show above the message
    /// box is View → Toggle Changed Files, not a setting here.
    fn view_settings(&self, cx: &mut Context<Self>) -> Div {
        column()
            .gap_4()
            .child(
                card_section("Appearance")
                    .child(self.theme_settings(cx))
                    .when_some(
                        self.preference_note(Some(PreferenceGroup::View)),
                        |el, note| {
                            el.child(tag("appearance-preference-note", note, colors().subtle))
                        },
                    ),
            )
            .child(self.advanced(
                SettingsTab::Appearance,
                |this, cx| this.appearance_advanced(cx),
                cx,
            ))
    }

    pub(super) fn set_changed_files_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        let mut value = self.preferences.value.clone();
        value.hide_changed_files = hidden;
        self.set_preferences(value, PreferenceGroup::View, cx);
        // Lists were not fetched while hidden.
        if !hidden {
            self.workspace.thread_files.reset();
            self.thread_files_snapshot(cx);
        }
    }

    /// Pi's default approvals. The detail names what commands reach in the
    /// open project, since that is where the next thread will run.
    pub(super) fn approval_setting(&self, cx: &mut Context<Self>) -> Div {
        let ask = self.preferences.value.ask_before_actions;
        let mut choices = segmented();
        for (index, (label, value)) in [("Automatic", false), ("Ask each time", true)]
            .into_iter()
            .enumerate()
        {
            choices = choices.child(
                segment(("approval-mode", index), label, value == ask)
                    .role(Role::RadioButton)
                    .aria_toggled(if value == ask {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .aria_label(format!("Approvals: {label}"))
                    .on_activate(cx, move |this, _, cx| {
                        let mut preferences = this.preferences.value.clone();
                        preferences.ask_before_actions = value;
                        this.set_preferences(preferences, PreferenceGroup::Approvals, cx);
                    }),
            );
        }
        let detail = if self.host.connection.connected && self.host.protocol() < 2 {
            "This host asks before every edit and command. Update the host to use Automatic."
        } else if ask {
            "Each edit and command waits for Allow once."
        } else {
            // Settings describes no one project, the open one included.
            "Runs without asking, under each project's command policy. Applies from your next message."
        };
        column()
            .gap_3()
            .child(card_setting("Approvals", detail, choices))
            .when_some(
                self.preference_note(Some(PreferenceGroup::Approvals)),
                |el, note| el.child(tag("approval-preference-note", note, colors().subtle)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::SettingsTab;

    /// A tab's element ID is its position, so the order and the IDs agree.
    #[test]
    fn each_tab_is_drawn_once_at_its_own_position() {
        for (index, tab) in SettingsTab::ALL.into_iter().enumerate() {
            assert_eq!(tab as usize, index, "{tab:?}");
        }
        let labels = SettingsTab::ALL
            .map(SettingsTab::label)
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(labels.len(), SettingsTab::ALL.len());
        assert_eq!(SettingsTab::default(), SettingsTab::NewThreads);
        assert_eq!(SettingsTab::NewThreads.label(), "New threads");
    }
}
