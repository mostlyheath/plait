use super::{Plait, theme::*};
use gpui::{prelude::*, *};
use plait_client::host::ApprovalMode;

impl Plait {
    /// What to say, and offer, when no thread is selected.
    fn idle_prompt(&self) -> (&'static str, String, Option<&'static str>) {
        let machine = &self.active_project().machines[0].name;
        if self.host.connection.connecting {
            (
                "Connecting…",
                format!("Looking for the Plait host on {machine}."),
                None,
            )
        } else if !self.host.connection.connected {
            (
                "Not connected",
                format!(
                    "Threads run in the Plait host on {machine}. Start it with plait-host start, then Reconnect. Closing Plait never stops running work."
                ),
                Some("Reconnect"),
            )
        } else if self.host.connection.threads().is_empty() {
            (
                "No threads yet",
                plait_client::host::policy::idle_detail(
                    self.next_approval_mode() != Some(ApprovalMode::Auto),
                    self.command_policy(),
                )
                .into(),
                Some("New thread"),
            )
        } else {
            (
                "Select a thread",
                "Choose one in the sidebar, or press ⌘⌥1.".into(),
                Some("New thread"),
            )
        }
    }

    /// The workspace before a thread is chosen. Nothing here runs an agent.
    pub(super) fn idle(&self, _wide: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, detail, action) = self.idle_prompt();
        // The action sits directly under its message, inside the centered group.
        let mut body = empty(title, detail);
        if let Some(action) = action {
            let reconnect = action == "Reconnect";
            let tone = if reconnect {
                Tone::Filled
            } else {
                Tone::Primary
            };
            body = body.child(
                toned_button("idle-action", action, tone)
                    .mt_2()
                    .on_activate(cx, move |this, window, cx| {
                        if reconnect {
                            this.reconnect_host(window, cx);
                        } else {
                            this.open_draft(window, cx);
                        }
                    }),
            );
        }
        row()
            .gap_0()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .when(!self.panel_fills(), |el| {
                el.child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .child(body)
                        // The header and the sidebar name the project, machine, and branch.
                        .child(self.idle_facts()),
                )
            })
            .when(self.panel_is_open(), |el| el.child(self.review_panel(cx)))
    }

    /// The model a new thread starts with: the one fact Home says that the
    /// header and the sidebar do not.
    fn idle_facts(&self) -> impl IntoElement {
        div()
            .flex_shrink_0()
            .px_6()
            .pb_3()
            .when_some(self.new_thread_note(), |el, note| {
                el.child(
                    div()
                        .w_full()
                        .max_w(px(super::CONTENT_WIDTH))
                        .mx_auto()
                        .px_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(colors().subtle))
                        .child(a11y_text("idle-model-note", note)),
                )
            })
    }
}
