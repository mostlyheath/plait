//! Sidebar section, cards, thread header, and background host actions for automations.
//!
//! All socket I/O runs on the background executor; render reads only cached state.

use super::{
    Plait,
    navigation::{anchored_row_menu, card_mark, now_ms},
    theme::*,
    thread_controls::TextTooltip,
};
use gpui::{prelude::*, *};
use plait_client::{
    automations::{
        AutomationItem, CardMark, Detail, FirstRun, RunRow, action_checks, card_face, ended_word,
        format_last_result, format_next_run, outcome_label, read_detail, run_message_id, runs,
        schedule_with_zone, schedule_words, state_label,
    },
    host::{
        self,
        automations::{OccurrenceOutcome, State},
    },
};
use std::time::Duration;

/// How often, and how many times, a first run waits on set-up: two minutes.
const FIRST_RUN_WAIT: Duration = Duration::from_millis(500);
const FIRST_RUN_WAITS: u32 = 240;
/// The list is read again every this many waits: five seconds.
const FIRST_RUN_REFRESH: u32 = 10;

fn state_tint(state: State) -> u32 {
    let palette = colors();
    match state {
        State::Active => palette.mint,
        State::Paused => palette.amber,
        State::Preparing => palette.blue,
        State::Failed => palette.red,
        State::Unsupported => palette.subtle,
    }
}

fn outcome_tint(outcome: OccurrenceOutcome) -> u32 {
    let palette = colors();
    match outcome {
        OccurrenceOutcome::Failed => palette.red,
        OccurrenceOutcome::Paused | OccurrenceOutcome::Skipped | OccurrenceOutcome::Missed => {
            palette.amber
        }
        OccurrenceOutcome::Pending | OccurrenceOutcome::Queued | OccurrenceOutcome::Other => {
            palette.subtle
        }
    }
}

fn ended_tint(outcome: host::TurnOutcome) -> u32 {
    let palette = colors();
    match outcome {
        host::TurnOutcome::Finished => palette.subtle,
        host::TurnOutcome::Failed => palette.red,
        host::TurnOutcome::Stopped | host::TurnOutcome::Interrupted => palette.amber,
    }
}

fn state_mark(state: State, color: u32, connected: bool) -> AnyElement {
    if state == State::Preparing && connected {
        running_mark(px(13.)).into_any_element()
    } else {
        dot(color).size(px(7.)).into_any_element()
    }
}

fn face_color(mark: CardMark, selected: bool) -> u32 {
    match mark {
        CardMark::Thread(state) => thread_row_colors(state, selected).0,
        CardMark::Preparing => colors().blue,
        CardMark::SetupFailed => colors().red,
        CardMark::Unsupported => colors().subtle,
    }
}

fn face_mark(mark: CardMark, color: u32, connected: bool) -> AnyElement {
    match mark {
        CardMark::Thread(state) => card_mark(state, color, px(7.), connected),
        CardMark::Preparing if connected => running_mark(px(13.)).into_any_element(),
        CardMark::Preparing | CardMark::SetupFailed | CardMark::Unsupported => {
            dot(color).size(px(7.)).into_any_element()
        }
    }
}

/// The menu a card's `automation-actions` button and right-click open.
fn card_menu_id(id: &str) -> String {
    format!("automation:{id}")
}

fn detail_line() -> Div {
    row()
        .pl(px(15.))
        .gap(px(5.))
        .line_height(px(14.))
        .text_size(px(11.))
        .text_color(rgb(colors().subtle))
}

fn reason_line(index: usize, reason: String, tint: u32) -> Div {
    detail_line().text_color(rgb(tint)).child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .child(a11y_text(("automation-reason", index), reason)),
    )
}

fn occurrence_note(outcome: OccurrenceOutcome, detail: Option<&str>) -> (String, bool) {
    let detail = detail.map(str::trim).filter(|text| !text.is_empty());
    match outcome {
        OccurrenceOutcome::Pending => ("Run requested…".into(), false),
        OccurrenceOutcome::Queued => ("Run started.".into(), false),
        OccurrenceOutcome::Skipped => (
            detail.map_or_else(|| "Run skipped.".into(), |d| format!("Skipped: {d}")),
            false,
        ),
        OccurrenceOutcome::Paused => (
            detail.map_or_else(|| "Automation paused.".into(), |d| format!("Paused: {d}")),
            true,
        ),
        OccurrenceOutcome::Failed => (
            detail.map_or_else(|| "Run failed.".into(), |d| format!("Failed: {d}")),
            true,
        ),
        OccurrenceOutcome::Missed => ("Occurrence missed.".into(), false),
        OccurrenceOutcome::Other => (format!("Occurrence {}.", outcome_label(outcome)), false),
    }
}

impl Plait {
    /// Probes and refreshes the host's automations list on the background executor.
    /// Hosts older than automations return `Ok(None)`, hiding the section.
    pub(super) fn refresh_automations(&mut self, cx: &mut Context<Self>) {
        if !self.host.connection.connected {
            return;
        }
        let epoch = self.host.connection.epoch;
        let Some(generation) = self.automations.begin_refresh(epoch) else {
            return;
        };
        self.automation_timer = None;
        let client = self.host_client();
        let task = cx.background_executor().spawn(async move {
            let Some(summaries) = host::automations::list(&client)? else {
                return Ok::<_, host::Error>(None);
            };
            let mut items = Vec::with_capacity(summaries.len());
            for summary in summaries {
                let id = summary.id.clone();
                let mut item = AutomationItem::from_summary(summary);
                if !item.supported() {
                    items.push(item);
                    continue;
                }
                match read_detail(&client, &id) {
                    Ok(detail) => item.apply_detail(detail),
                    Err(host::Error::Rejected(reason)) if reason.code == "not_found" => continue,
                    Err(host::Error::Protocol(_)) => item.summary.state = State::Unsupported,
                    Err(_) => {}
                }
                items.push(item);
            }
            Ok(Some(items))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.host.connection.epoch != epoch {
                    return;
                }
                let result = result.map_err(|error| error.to_string());
                if this.automations.apply_list(epoch, generation, result) {
                    this.navigation.invalidate_rows();
                    let delay = this.automations.next_refresh_delay(now_ms());
                    if this.automations.refresh_queued {
                        this.refresh_automations(cx);
                    } else if let Some(delay) = delay {
                        this.schedule_automation_refresh(epoch, generation, delay, cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn apply_automation_detail(
        &mut self,
        epoch: u64,
        detail: Detail,
        cx: &mut Context<Self>,
    ) -> bool {
        let applied = self.automations.apply_detail(epoch, detail);
        if applied && self.automations.refresh_queued && !self.automations.loading {
            self.refresh_automations(cx);
        }
        applied
    }

    fn schedule_automation_refresh(
        &mut self,
        epoch: u64,
        generation: u64,
        delay: Duration,
        cx: &mut Context<Self>,
    ) {
        self.automation_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.host.connection.connected
                    && this.host.connection.epoch == epoch
                    && this.automations.generation == generation
                {
                    this.refresh_automations(cx);
                }
            });
        }));
    }

    pub(super) fn refresh_automation_detail(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.host.connection.connected || !self.automations.supported {
            return;
        }
        let epoch = self.host.connection.epoch;
        let client = self.host_client();
        let revision = self.automations.card_revision(&id);
        let request_id = id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { read_detail(&client, &request_id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.host.connection.epoch != epoch
                    || this.automations.card_revision(&id) != revision
                {
                    return;
                }
                match result {
                    Ok(detail) => {
                        if this.apply_automation_detail(epoch, detail, cx) {
                            this.navigation.invalidate_rows();
                            cx.notify();
                        }
                    }
                    Err(host::Error::Rejected(reason)) if reason.code == "not_found" => {
                        if this.automations.apply_deleted(epoch, &id) {
                            this.navigation.invalidate_rows();
                            cx.notify();
                        }
                    }
                    Err(_) => {}
                }
            });
        })
        .detach();
    }

    pub(super) fn open_automation(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.automations.by_id(&id).cloned() else {
            return;
        };
        if !item.supported() {
            return;
        }
        match item.summary.state {
            State::Unsupported => {}
            State::Preparing => {
                self.refresh_automations(cx);
            }
            // Set-up never made a thread to open; offer what can be done instead.
            State::Failed => self.open_row_menu(card_menu_id(&id), window, cx),
            State::Active | State::Paused => {
                if let Some(thread_id) = item.effective_thread_id().map(str::to_owned) {
                    self.refresh_automation_detail(id, cx);
                    self.open_automation_thread(thread_id, window, cx);
                    return;
                }
                if !self.host.connection.connected {
                    return;
                }
                let epoch = self.host.connection.epoch;
                let client = self.host_client();
                let revision = self.automations.card_revision(&id);
                let fetch_id = id.clone();
                let task = cx
                    .background_executor()
                    .spawn(async move { read_detail(&client, &fetch_id) });
                cx.spawn_in(window, async move |this, cx| {
                    let result = task.await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        if this.host.connection.epoch != epoch
                            || this.automations.card_revision(&id) != revision
                        {
                            return;
                        }
                        if let Ok(detail) = result {
                            let thread_id = detail.reply.automation.thread_id.clone();
                            this.apply_automation_detail(epoch, detail, cx);
                            this.navigation.invalidate_rows();
                            if let Some(thread_id) = thread_id {
                                this.open_automation_thread(thread_id, window, cx);
                            }
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
    }

    fn open_automation_thread(
        &mut self,
        thread_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_overview(window, cx);
        if self
            .host
            .connection
            .threads()
            .iter()
            .any(|thread| thread.id == thread_id)
        {
            self.automations.pending_open_thread = None;
            self.select_host_thread(thread_id, window, cx);
        } else {
            self.automations.pending_open_thread = Some(thread_id);
            self.refresh_thread_list(window, cx);
        }
    }

    pub(super) fn open_pending_automation_thread(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(thread_id) = self.automations.pending_open_thread.clone() else {
            return;
        };
        if self
            .host
            .connection
            .threads()
            .iter()
            .any(|thread| thread.id == thread_id)
        {
            self.automations.pending_open_thread = None;
            self.select_host_thread(thread_id, window, cx);
        }
    }

    fn toggle_automation_pause(&mut self, id: String, pause: bool, cx: &mut Context<Self>) {
        if !self.host.connection.connected {
            return;
        }
        let epoch = self.host.connection.epoch;
        let Some(generation) = self.automations.begin_action(epoch, id.clone()) else {
            return;
        };
        self.automations.clear_note(&id);
        cx.notify();
        let client = self.host_client();
        let target_id = id.clone();
        let task = cx.background_executor().spawn(async move {
            let summary = if pause {
                host::automations::pause(&client, &target_id)?
            } else {
                host::automations::resume(&client, &target_id)?
            };
            let detail = read_detail(&client, &target_id).ok();
            Ok::<_, host::Error>((summary, detail))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this.automations.finish_action(epoch, generation) {
                    return;
                }
                match result {
                    Ok((summary, detail)) => {
                        this.automations.record_successful_action(&id);
                        this.automations.apply_summary(epoch, summary);
                        if let Some(detail) = detail {
                            this.apply_automation_detail(epoch, detail, cx);
                        }
                        this.refresh_automations(cx);
                        this.navigation.invalidate_rows();
                    }
                    Err(error) => {
                        this.automations.set_note(id, error.to_string(), true);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn settle_run_click(
        &mut self,
        generation: u64,
        id: String,
        click: String,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.automations.epoch;
        let machine = self.machines.active.clone();
        let Some(journal) = self.session.journal.clone() else {
            return;
        };
        let target = id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { journal.clear_run_click(&machine, &target, &click) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.automations.finish_action(epoch, generation) {
                    if let Err(error) = result {
                        this.automations.set_note(id.clone(), error, true);
                    }
                    this.refresh_automation_detail(id, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Create and run once now: asks for the run once the automation is set
    /// up, and opens its thread. Set-up reports through the list, so this
    /// reads it and asks for it again every few seconds. The wish lasts
    /// while this window stays connected to the machine.
    pub(super) fn watch_first_run(
        &mut self,
        id: String,
        epoch: u64,
        waited: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.host.connection.epoch != epoch {
            return;
        }
        match self.automations.first_run_step(&id) {
            FirstRun::Start => {
                self.automations.first_run = None;
                self.run_automation_now(id.clone(), cx);
                self.open_automation(id, window, cx);
            }
            FirstRun::Wait if waited < FIRST_RUN_WAITS => {
                // The list's own polling of a set-up backs off and stops.
                if waited % FIRST_RUN_REFRESH == FIRST_RUN_REFRESH - 1 {
                    self.refresh_automations(cx);
                }
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(FIRST_RUN_WAIT).await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.watch_first_run(id, epoch, waited + 1, window, cx);
                    });
                })
                .detach();
            }
            FirstRun::Wait => {
                self.automations.first_run = None;
                self.automations.set_note(
                    id,
                    "Still setting up, so no run was started. Use Run now when it is ready.".into(),
                    false,
                );
                cx.notify();
            }
            // A set-up that failed says so on its card.
            FirstRun::GiveUp => self.automations.first_run = None,
        }
    }

    fn run_automation_now(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.host.connection.connected || !self.session.ready() {
            return;
        }
        let Some(journal) = self.session.journal.clone() else {
            return;
        };
        let epoch = self.host.connection.epoch;
        let Some(generation) = self.automations.begin_action(epoch, id.clone()) else {
            return;
        };
        self.automations.clear_note(&id);
        cx.notify();
        let machine = self.machines.active.clone();
        let client = self.host_client();
        let target_id = id.clone();
        let task = cx.background_executor().spawn(async move {
            let click = journal
                .run_click(&machine, &target_id)
                .map_err(host::Error::Protocol)?;
            host::automations::run_now(&client, &target_id, &click)
                .map(|occurrence| (occurrence, click))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.automations.epoch != epoch
                    || this.automations.action_generation != generation
                {
                    return;
                }
                match result {
                    Ok((occurrence, click)) => {
                        this.automations.record_successful_action(&id);
                        let (message, is_error) =
                            occurrence_note(occurrence.outcome, occurrence.detail.as_deref());
                        this.automations.set_note(id.clone(), message, is_error);
                        if matches!(
                            occurrence.outcome,
                            OccurrenceOutcome::Pending | OccurrenceOutcome::Other
                        ) {
                            this.poll_run_receipt(
                                generation,
                                id,
                                click,
                                occurrence.request_id,
                                0,
                                cx,
                            );
                        } else {
                            this.settle_run_click(generation, id, click, cx);
                        }
                    }
                    Err(error) => {
                        this.automations.finish_action(epoch, generation);
                        this.automations.set_note(id, error.to_string(), true);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_run_receipt(
        &mut self,
        generation: u64,
        id: String,
        click: String,
        occurrence_request_id: String,
        attempt: usize,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.automations.epoch;
        if attempt >= 8 || !self.host.connection.connected {
            self.automations.finish_action(epoch, generation);
            self.automations.set_note(
                id,
                "Run unconfirmed. Retry to check the same request.".into(),
                false,
            );
            cx.notify();
            return;
        }
        let client = self.host_client();
        let target_id = id.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            let detail = cx
                .background_executor()
                .spawn(async move { read_detail(&client, &target_id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.host.connection.epoch != epoch
                    || this.automations.action_generation != generation
                {
                    return;
                }
                if let Ok(detail) = detail {
                    let receipt = detail
                        .reply
                        .occurrences
                        .iter()
                        .find(|occ| occ.request_id == occurrence_request_id)
                        .cloned();
                    this.apply_automation_detail(epoch, detail, cx);
                    this.navigation.invalidate_rows();
                    if let Some(receipt) = receipt.filter(|r| {
                        !matches!(
                            r.outcome,
                            OccurrenceOutcome::Pending | OccurrenceOutcome::Other
                        )
                    }) {
                        let (message, is_error) =
                            occurrence_note(receipt.outcome, receipt.detail.as_deref());
                        this.automations.set_note(id.clone(), message, is_error);
                        this.settle_run_click(generation, id, click, cx);
                        this.refresh_automations(cx);
                        cx.notify();
                        return;
                    }
                }
                this.poll_run_receipt(
                    generation,
                    id,
                    click,
                    occurrence_request_id,
                    attempt + 1,
                    cx,
                );
            });
        })
        .detach();
    }

    pub(super) fn delete_automation(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.host.connection.connected {
            return;
        }
        let epoch = self.host.connection.epoch;
        let Some(generation) = self.automations.begin_action(epoch, id.clone()) else {
            return;
        };
        self.automations.clear_note(&id);
        cx.notify();
        let client = self.host_client();
        let target_id = id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { host::automations::delete(&client, &target_id) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this.automations.finish_action(epoch, generation) {
                    return;
                }
                match result {
                    Ok(_) => {
                        this.automations.record_successful_action(&id);
                        this.automations.apply_deleted(epoch, &id);
                        this.navigation.invalidate_rows();
                    }
                    Err(error) => {
                        this.automations.set_note(id, error.to_string(), true);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn automations_header_row(
        &self,
        after: bool,
        folded: Option<usize>,
        focus: &FocusHandle,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let expanded = !self.automations.collapsed;
        let count = self.automations.items.len();
        let group = SharedString::from("automations-section-row");
        column()
            .w_full()
            // Padding and a spacer, never a margin: the list sizes a row
            // without its margins but still offsets it by them, so a top
            // margin pushes the header over the row below it.
            .when(after, |el| {
                el.pt(px(8.)).child(
                    div()
                        .h(px(9.))
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(rgb(colors().border)),
                )
            })
            .child(
                row()
                    .group(group.clone())
                    .h(px(26.))
                    .gap_0()
                    .child(
                        nav_row(
                            "automations-header",
                            format!("Automations section, {count}"),
                            false,
                        )
                        .w_auto()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .px(px(9.))
                        .track_focus(focus)
                        .role(Role::TreeItem)
                        .aria_level(1)
                        .aria_expanded(expanded)
                        .child(icon(if expanded { "down" } else { "right" }).size(px(9.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(rgb(colors().subtle))
                                .font_weight(FontWeight::MEDIUM)
                                .child("Automations"),
                        )
                        .when_some(folded, |el, count| {
                            el.child(
                                tag(
                                    "automations-folded-count",
                                    count.to_string(),
                                    colors().subtle,
                                )
                                .flex_shrink_0(),
                            )
                        })
                        .on_activate(cx, |this, _, cx| {
                            this.automations.collapsed = !this.automations.collapsed;
                            this.navigation.invalidate_rows();
                            cx.notify();
                        }),
                    )
                    .child(
                        icon_button("automations-refresh", "refresh", "Refresh automations")
                            .size(px(22.))
                            .opacity(if focused { 1. } else { 0. })
                            .group_hover(group, |s| s.opacity(1.))
                            .focus_visible(|s| s.border_color(rgb(colors().blue)).opacity(1.))
                            .tooltip(|_, cx| {
                                cx.new(|_| TextTooltip("Refresh automations".into())).into()
                            })
                            .on_activate(cx, |this, _, cx| this.refresh_automations(cx)),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn automations_new_row(
        &self,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        nav_row("automations-new", "New automation…", false)
            .role(Role::TreeItem)
            .aria_level(2)
            .track_focus(focus)
            .h(px(30.))
            .px(px(9.))
            .gap(px(6.))
            .child(icon("plus").size(px(14.)).text_color(rgb(colors().mint)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(12.5))
                    .text_color(rgb(colors().muted))
                    .child("New automation…"),
            )
            .on_activate(cx, |this, window, cx| this.open_automation_form(window, cx))
            .into_any_element()
    }

    pub(super) fn automations_empty_row(&self, focus: &FocusHandle) -> AnyElement {
        let (label, tint) = match &self.automations.error {
            Some(error) => (error.clone(), colors().amber),
            None => ("No automations yet.".into(), colors().subtle),
        };
        div()
            .id("automations-empty")
            .track_focus(focus)
            .role(Role::TreeItem)
            .aria_level(2)
            .aria_label(label.clone())
            .audited()
            .px(px(9.))
            .py(px(6.))
            .text_size(px(11.))
            .text_color(rgb(tint))
            .child(label)
            .into_any_element()
    }

    pub(super) fn automation_card(
        &self,
        index: usize,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(item) = self.automations.items.get(index) else {
            return div().into_any_element();
        };
        let palette = colors();
        let now = now_ms();
        let id = item.summary.id.clone();
        let state = item.summary.state;
        let connected = self.host.connection.connected;
        let thread = item
            .effective_thread_id()
            .and_then(|thread| self.thread_index(thread))
            .map(|index| &self.host.connection.threads()[index]);
        let face = card_face(item, thread, &self.lists().unread);
        let selected = item
            .effective_thread_id()
            .is_some_and(|tid| self.host.thread.selected.as_deref() == Some(tid));
        let mark_color = face_color(face.mark, selected);
        let paused = state == State::Paused;
        let pause_reason = item.effective_pause_reason().map(str::to_owned);
        let error = item.effective_error().map(str::to_owned);
        let schedule_short = schedule_words(&item.summary.schedule);
        let schedule_full = schedule_with_zone(&item.summary.schedule);
        let target = item.summary.target_path.display().to_string();
        let next_run = format_next_run(item.summary.next_run, now);
        let last_result = format_last_result(item.summary.last_result.as_ref(), now);
        let has_menu = item.supported();
        let menu_id = card_menu_id(&id);
        let menu_open = self.navigation.menu.as_ref() == Some(&menu_id);
        // The strip at the top of an open automation's thread asks instead.
        let confirming =
            !selected && self.automations.confirm_delete.as_deref() == Some(id.as_str());
        let can_delete = action_checks(item, connected, self.automations.busy.is_some()).can_delete;
        let alert = self
            .automations
            .note
            .as_ref()
            .filter(|(owner, _, is_error)| !selected && *is_error && owner == &id)
            .map(|(_, message, _)| message.clone());

        let mut tooltip_parts = vec![format!("{} · {}", item.summary.name, face.spoken)];
        if paused {
            tooltip_parts.push(match &pause_reason {
                Some(reason) => format!("Paused: {reason}"),
                None => "Paused".into(),
            });
        }
        if let Some(err) = &error {
            tooltip_parts.push(format!("Error: {err}"));
        }
        tooltip_parts.push(format!("Schedule: {schedule_full}"));
        tooltip_parts.push(format!("Folder: {target}"));
        if let Some(next) = &next_run {
            tooltip_parts.push(next.clone());
        }
        if let Some(last) = &last_result {
            tooltip_parts.push(format!("Last: {}", last.full));
        }
        let tooltip = tooltip_parts.join("\n");

        let mut accessible = format!("Automation {} · {}", item.summary.name, face.spoken);
        if paused {
            accessible.push_str(". Paused");
            if let Some(reason) = &pause_reason {
                accessible.push_str(&format!(": {reason}"));
            }
        }
        if let Some(err) = &error {
            accessible.push_str(&format!(". {err}"));
        }
        accessible.push_str(&format!(". {schedule_short}. Folder {target}"));
        if let Some(next) = &next_run {
            accessible.push_str(&format!(". {next}"));
        }
        if let Some(last) = &last_result {
            accessible.push_str(&format!(". Last {}", last.full));
        }

        let open_id = id.clone();
        let delete_id = id.clone();
        let context_id = menu_id.clone();
        let actions_id = menu_id.clone();
        let group = SharedString::from(format!("automation-card-{index}"));

        column()
            .id(("automation-item", index))
            .w_full()
            .pb(px(2.))
            .relative()
            .group(group.clone())
            .when(has_menu, |el| {
                el.capture_any_mouse_down(cx.listener(
                    move |this, event: &MouseDownEvent, window, cx| {
                        if event.button == MouseButton::Right {
                            this.open_row_menu(context_id.clone(), window, cx);
                            window.prevent_default();
                        }
                    },
                ))
            })
            .child(
                nav_row(("automation-card", index), accessible, selected)
                    .role(Role::TreeItem)
                    .disabled(!item.supported())
                    .aria_level(2)
                    .aria_selected(selected)
                    .track_focus(focus)
                    .h_auto()
                    .flex_col()
                    .items_stretch()
                    .px(px(8.))
                    .pt(px(6.))
                    .pb(px(7.))
                    .gap(px(3.))
                    .when(selected, |el| {
                        el.border_color(rgb(palette.edge))
                            .hover(|s| s.bg(rgba(colors().hover)))
                            .active(|s| s.opacity(0.6))
                    })
                    .tooltip(move |_, cx| cx.new(|_| TextTooltip(tooltip.clone())).into())
                    .child(
                        row()
                            .line_height(px(16.))
                            .gap(px(2.))
                            // Room for the actions button, as on a thread card.
                            .when(has_menu, |el| el.pr(px(19.)))
                            .child(
                                row()
                                    .w(px(13.))
                                    .justify_center()
                                    .flex_shrink_0()
                                    .child(face_mark(face.mark, mark_color, connected)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.))
                                    .when(face.emphasis, |el| {
                                        el.text_color(rgb(palette.strong))
                                            .font_weight(FontWeight::MEDIUM)
                                    })
                                    .when(!face.emphasis, |el| el.text_color(rgb(palette.muted)))
                                    .child(item.summary.name.clone()),
                            )
                            .when_some(face.word, |el, word| {
                                el.child(
                                    tag(("automation-state", index), word, mark_color)
                                        .font_weight(FontWeight::MEDIUM)
                                        .flex_shrink_0(),
                                )
                            }),
                    )
                    // Why set-up failed comes before the schedule it never reached.
                    .when_some(error, |el, reason| {
                        el.child(reason_line(index, reason, palette.red))
                    })
                    .child(
                        detail_line()
                            .child(icon("clock").size(px(11.)).text_color(rgb(palette.subtle)))
                            .when(paused, |el| {
                                el.child(
                                    tag(("automation-paused", index), "Paused", palette.amber)
                                        .flex_shrink_0(),
                                )
                            })
                            .child(div().flex_1().min_w_0().truncate().child(schedule_short))
                            .when_some(next_run, |el, next| {
                                el.child(
                                    div()
                                        .flex_shrink_0()
                                        .font_family(mono())
                                        .font_features(tabular_nums())
                                        .child(next),
                                )
                            }),
                    )
                    .when_some(pause_reason, |el, reason| {
                        el.child(reason_line(index, reason, palette.amber))
                    })
                    .when_some(last_result, |el, last| {
                        el.child(
                            detail_line()
                                .text_color(rgb(outcome_tint(last.outcome)))
                                .child(
                                    div().flex_1().min_w_0().truncate().child(a11y_text(
                                        ("automation-latest", index),
                                        last.compact,
                                    )),
                                ),
                        )
                    })
                    .on_activate(cx, move |this, window, cx| {
                        this.open_automation(open_id.clone(), window, cx)
                    }),
            )
            .when(has_menu, |el| {
                el.child(
                    icon_button(
                        ("automation-actions", index),
                        "more",
                        format!("Actions for {}", item.summary.name),
                    )
                    .absolute()
                    .top(px(5.))
                    .right(px(4.))
                    .size(px(20.))
                    .opacity(if menu_open { 1. } else { 0. })
                    .group_hover(group, |s| s.opacity(1.))
                    .focus_visible(|s| focused_control(s).opacity(1.))
                    .on_activate(cx, move |this, window, cx| {
                        this.open_row_menu(actions_id.clone(), window, cx);
                        cx.stop_propagation();
                    }),
                )
            })
            // A zero-width anchor at the button's edge, as the thread menu uses.
            .when(menu_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(27.))
                        .right(px(4.))
                        .child(self.automation_menu(&id, cx)),
                )
            })
            .when_some(alert, |el, message| {
                el.child(
                    tag(("automation-card-error", index), message, palette.red)
                        .id(("automation-card-alert", index))
                        .role(Role::Alert)
                        .pl(px(23.))
                        .pr(px(8.))
                        .audited(),
                )
            })
            .when(confirming, |el| {
                el.child(
                    row()
                        .pl(px(23.))
                        .pr(px(8.))
                        .py(px(4.))
                        .gap_1()
                        .child(
                            toned_button(
                                ("automation-card-delete-confirm", index),
                                "Delete",
                                Tone::Filled,
                            )
                            .h(px(22.))
                            .text_color(rgb(palette.red))
                            .disabled(!can_delete)
                            .when(can_delete, |el| {
                                el.on_activate(cx, move |this, _, cx| {
                                    this.delete_automation(delete_id.clone(), cx)
                                })
                            }),
                        )
                        .child(
                            button(("automation-card-delete-cancel", index), "Cancel")
                                .h(px(22.))
                                .on_activate(cx, |this, _, cx| {
                                    this.automations.set_confirm_delete(None);
                                    this.navigation.invalidate_rows();
                                    cx.notify();
                                }),
                        ),
                )
            })
            .into_any_element()
    }

    /// A card's actions, with the checks and hover text of the strip at the
    /// top of the automation's thread.
    fn automation_menu(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(item) = self.automations.by_id(id) else {
            return div().into_any_element();
        };
        let checks = action_checks(
            item,
            self.host.connection.connected,
            self.automations.busy.is_some(),
        );
        let failed = item.summary.state == State::Failed;
        let paused = checks.paused;
        let entry =
            |key: &'static str,
             label: &'static str,
             enabled: bool,
             tip: &'static str,
             first: bool,
             action: fn(&mut Self, String, &mut Window, &mut Context<Self>)| {
                let id = id.to_owned();
                button(key, label)
                    .when(first, |el| {
                        el.when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                            el.track_focus(focus)
                        })
                    })
                    .disabled(!enabled)
                    .aria_description(tip)
                    .tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.into())).into())
                    .when(enabled, |el| {
                        el.on_activate(cx, move |this, window, cx| {
                            this.dismiss_row_menu(window, cx);
                            action(this, id.clone(), window, cx);
                        })
                    })
            };
        let ask_delete = |this: &mut Self, id: String, _: &mut Window, cx: &mut Context<Self>| {
            this.automations.set_confirm_delete(Some(id));
            this.navigation.invalidate_rows();
            cx.notify();
        };
        let panel = self.row_menu_panel(card_menu_id(id), false, cx).child(
            tag(
                "automation-menu-title",
                item.summary.name.clone(),
                colors().strong,
            )
            .truncate(),
        );
        let panel = if failed {
            panel
                .child(entry(
                    "automation-menu-retry",
                    "Edit and try again…",
                    checks.can_retry,
                    if checks.can_retry {
                        "Open a new form with these settings. Creating it removes this one."
                    } else {
                        checks.edit_tip
                    },
                    true,
                    |this, id, window, cx| this.open_automation_retry(id, window, cx),
                ))
                .child(entry(
                    "automation-menu-delete",
                    "Delete…",
                    checks.can_delete,
                    checks.delete_tip,
                    false,
                    ask_delete,
                ))
        } else {
            panel
                .child(entry(
                    "automation-menu-run",
                    "Run now",
                    checks.can_schedule,
                    checks.run_tip,
                    true,
                    |this, id, _, cx| this.run_automation_now(id, cx),
                ))
                .child(entry(
                    "automation-menu-pause",
                    if paused { "Resume" } else { "Pause" },
                    checks.can_schedule,
                    checks.pause_tip,
                    false,
                    if paused {
                        |this, id, _, cx| this.toggle_automation_pause(id, false, cx)
                    } else {
                        |this, id, _, cx| this.toggle_automation_pause(id, true, cx)
                    },
                ))
                .child(entry(
                    "automation-menu-edit",
                    "Edit…",
                    checks.can_edit,
                    checks.edit_tip,
                    false,
                    |this, id, window, cx| this.open_automation_edit(id, window, cx),
                ))
                .child(entry(
                    "automation-menu-delete",
                    "Delete…",
                    checks.can_delete,
                    checks.delete_tip,
                    false,
                    ask_delete,
                ))
        };
        anchored_row_menu(panel)
    }

    /// Scrolls the open conversation to the message a run sent, opening its
    /// turn first when that turn is folded away.
    pub(super) fn open_run_turn(&mut self, request_id: &str, cx: &mut Context<Self>) {
        let message = run_message_id(request_id);
        let layout = &self.workspace.live_layout;
        if !layout.row_of_message.contains_key(&message)
            && let Some(turn) = layout.turn_of_message.get(&message).cloned()
        {
            self.open_folded_turn(&turn, cx);
        }
        if let Some(&item_ix) = self.workspace.live_layout.row_of_message.get(&message) {
            self.workspace.live_scroll.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    /// The receipts the host keeps for the open automation, closed at first.
    /// `None` when there are none: a line with no data is not drawn.
    fn automation_runs(&self, item: &AutomationItem, cx: &mut Context<Self>) -> Option<Div> {
        let palette = colors();
        let runs = runs(item, &self.workspace.turn_records.data, now_ms());
        if runs.total == 0 {
            return None;
        }
        let id = item.summary.id.clone();
        let open = self.automations.runs_open.as_deref() == Some(id.as_str());
        let note = runs.note();
        let name = match &note {
            Some(note) => format!("Runs, {}. {}", runs.total, note.replace(" · ", ", ")),
            None => format!("Runs, {}", runs.total),
        };
        let toggle = button("automation-runs-toggle", "")
            .aria_label(name)
            .aria_expanded(open)
            .h(px(22.))
            .px(px(4.))
            .gap(px(6.))
            .child(icon(if open { "down" } else { "right" }).size(px(9.)))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(palette.muted))
                    .child("Runs"),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .font_family(mono())
                    .font_features(tabular_nums())
                    .text_color(rgb(palette.subtle))
                    .child(runs.total.to_string()),
            )
            .when_some(note, |el, note| {
                el.child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(palette.amber))
                        .child(note),
                )
            })
            .on_activate(cx, move |this, _, cx| {
                this.automations.toggle_runs(&id);
                cx.notify();
            });
        let layout = &self.workspace.live_layout;
        Some(
            column()
                .w_full()
                .items_start()
                .child(toggle)
                .when(open, |el| {
                    el.child(
                        column()
                            .id("automation-runs")
                            .role(Role::List)
                            .aria_label("Runs, newest first")
                            .audited()
                            .w_full()
                            .max_h(px(172.))
                            .overflow_y_scroll()
                            .pl(px(15.))
                            .children(runs.rows.iter().enumerate().map(|(index, run)| {
                                // Only a run whose message is loaded has a turn to open.
                                let loaded = layout
                                    .turn_of_message
                                    .contains_key(&run_message_id(&run.request_id));
                                self.run_row(index, run, loaded, cx)
                            }))
                            .when(runs.earlier > 0, |el| {
                                el.child(
                                    tag(
                                        "automation-runs-earlier",
                                        format!("and {} earlier", runs.earlier),
                                        palette.subtle,
                                    )
                                    .h(px(22.))
                                    .flex()
                                    .items_center(),
                                )
                            }),
                    )
                }),
        )
    }

    fn run_row(
        &self,
        index: usize,
        run: &RunRow,
        opens_turn: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = colors();
        let ended = run.ended.map(ended_word);
        let mut name = format!("{}. {}", run.when, run.what);
        if let Some(ended) = ended {
            name.push_str(&format!(". Turn {}", ended.to_lowercase()));
        }
        let what_tint = match run.outcome {
            OccurrenceOutcome::Queued => palette.text,
            outcome => outcome_tint(outcome),
        };
        let content = |el: Control| {
            el.h(px(22.))
                .w_full()
                .px(px(4.))
                .gap(px(10.))
                .text_size(px(11.))
                .child(
                    div()
                        // Room for the longest form, `Wed, Sep 30 at 23:59`, on one line.
                        .w(px(150.))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .font_family(mono())
                        .font_features(tabular_nums())
                        .text_color(rgb(palette.subtle))
                        .child(run.when.clone()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(what_tint))
                        .child(run.what.clone()),
                )
                .when_some(run.ended, |el, outcome| {
                    el.child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(ended_tint(outcome)))
                            .child(ended_word(outcome)),
                    )
                })
        };
        if !opens_turn {
            return content(
                row()
                    .id(("automation-run", index))
                    .role(Role::ListItem)
                    .aria_label(name)
                    // A control's outline, so every row's text starts in one column.
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .audited(),
            )
            .into_any_element();
        }
        let request = run.request_id.clone();
        content(
            button(("automation-run", index), "")
                .aria_label(format!("{name}. Open this run"))
                .justify_start()
                .font_weight(FontWeight::NORMAL),
        )
        .tooltip(|_, cx| {
            cx.new(|_| TextTooltip("Open this run in the thread".into()))
                .into()
        })
        .on_activate(cx, move |this, _, cx| this.open_run_turn(&request, cx))
        .into_any_element()
    }

    /// Compact header shown at the top of an automation's thread with schedule and controls.
    pub(super) fn automation_header(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected_thread = self.host.thread.selected.as_deref()?;
        let item = self.automations.by_thread(selected_thread)?;
        let palette = colors();
        let now = now_ms();
        let id = item.summary.id.clone();
        let state = item.summary.state;
        let state_word = state_label(state);
        let state_color = state_tint(state);
        let schedule = schedule_with_zone(&item.summary.schedule);
        let next_run = format_next_run(item.summary.next_run, now);
        let last_result = format_last_result(item.summary.last_result.as_ref(), now);
        let pause_reason = item.effective_pause_reason().map(str::to_owned);
        let note = self
            .automations
            .note
            .as_ref()
            .filter(|(note_id, _, _)| note_id == &id)
            .map(|(_, message, is_error)| (message.clone(), *is_error));

        let confirming = self.automations.confirm_delete.as_deref() == Some(id.as_str());
        let connected = self.host.connection.connected;
        let checks = action_checks(item, connected, self.automations.busy.is_some());
        let paused = checks.paused;
        let can_schedule_action = checks.can_schedule;
        let can_edit = checks.can_edit;
        let can_delete = checks.can_delete;
        let run_tip = checks.run_tip;
        let pause_tip = checks.pause_tip;
        let edit_tip = checks.edit_tip;
        let delete_tip = checks.delete_tip;
        let edit_id = id.clone();

        let run_id = id.clone();
        let toggle_id = id.clone();
        let ask_delete_id = id.clone();
        let confirm_delete_id = id.clone();

        Some(
            column()
                .id("automation-thread-header")
                .role(Role::Group)
                .aria_label(format!(
                    "Automation {} · {}. {}",
                    item.summary.name, state_word, schedule
                ))
                .audited()
                .w_full()
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(palette.border))
                .child(
                    column()
                        .w_full()
                        .max_w(px(CONTENT_WIDTH + 48.))
                        .mx_auto()
                        .px_6()
                        .py_2()
                        .gap_1()
                        .child(
                            row()
                                .w_full()
                                .flex_wrap()
                                .gap_x(px(8.))
                                .gap_y(px(6.))
                                .child(
                                    row()
                                        .flex_1()
                                        .min_w_0()
                                        .flex_wrap()
                                        .gap_x(px(8.))
                                        .gap_y(px(4.))
                                        .child(
                                            row()
                                                .gap(px(5.))
                                                .flex_shrink_0()
                                                .child(state_mark(state, state_color, connected))
                                                .child(
                                                    tag(
                                                        "automation-header-state",
                                                        state_word,
                                                        state_color,
                                                    )
                                                    .font_weight(FontWeight::MEDIUM),
                                                ),
                                        )
                                        .child(
                                            row()
                                                .gap(px(4.))
                                                .min_w_0()
                                                .child(
                                                    icon("clock")
                                                        .size(px(12.))
                                                        .text_color(rgb(palette.subtle)),
                                                )
                                                .child(
                                                    tag(
                                                        "automation-header-schedule",
                                                        schedule,
                                                        palette.text,
                                                    )
                                                    .text_size(px(12.)),
                                                ),
                                        )
                                        .when_some(next_run, |el, next| {
                                            el.child(
                                                tag("automation-header-next", next, palette.subtle)
                                                    .font_family(mono())
                                                    .font_features(tabular_nums())
                                                    .flex_shrink_0(),
                                            )
                                        })
                                        .when_some(last_result, |el, last| {
                                            el.child(
                                                tag(
                                                    "automation-header-last",
                                                    format!("Last: {}", last.full),
                                                    outcome_tint(last.outcome),
                                                )
                                                .flex_shrink_0(),
                                            )
                                        }),
                                )
                                .when(!confirming, |el| {
                                    el.child(
                                        row()
                                            .flex_shrink_0()
                                            .gap_1()
                                            .child(
                                                toned_button(
                                                    "automation-run-now",
                                                    "Run now",
                                                    Tone::Filled,
                                                )
                                                .h(px(24.))
                                                .disabled(!can_schedule_action)
                                                .aria_description(run_tip)
                                                .tooltip(move |_, cx| {
                                                    cx.new(|_| TextTooltip(run_tip.into())).into()
                                                })
                                                .when(can_schedule_action, |el| {
                                                    el.on_activate(cx, move |this, _, cx| {
                                                        this.run_automation_now(run_id.clone(), cx)
                                                    })
                                                }),
                                            )
                                            .child(
                                                button(
                                                    "automation-toggle-pause",
                                                    if paused { "Resume" } else { "Pause" },
                                                )
                                                .h(px(24.))
                                                .disabled(!can_schedule_action)
                                                .aria_description(pause_tip)
                                                .tooltip(move |_, cx| {
                                                    cx.new(|_| TextTooltip(pause_tip.into()))
                                                        .into()
                                                })
                                                .when(can_schedule_action, |el| {
                                                    el.on_activate(cx, move |this, _, cx| {
                                                        this.toggle_automation_pause(
                                                            toggle_id.clone(),
                                                            !paused,
                                                            cx,
                                                        )
                                                    })
                                                }),
                                            )
                                            .child(
                                                button("automation-edit", "Edit")
                                                    .h(px(24.))
                                                    .disabled(!can_edit)
                                                    .aria_description(edit_tip)
                                                    .tooltip(move |_, cx| {
                                                        cx.new(|_| TextTooltip(edit_tip.into()))
                                                            .into()
                                                    })
                                                    .when(can_edit, |el| {
                                                        el.on_activate(cx, move |this, window, cx| {
                                                            this.open_automation_edit(
                                                                edit_id.clone(),
                                                                window,
                                                                cx,
                                                            )
                                                        })
                                                    }),
                                            )
                                            .child(
                                                button("automation-delete", "Delete")
                                                    .h(px(24.))
                                                    .text_color(rgb(palette.red))
                                                    .disabled(!can_delete)
                                                    .aria_description(delete_tip)
                                                    .tooltip(move |_, cx| {
                                                        cx.new(|_| TextTooltip(delete_tip.into()))
                                                            .into()
                                                    })
                                                    .when(can_delete, |el| {
                                                        el.on_activate(cx, move |this, _, cx| {
                                                            this.automations.set_confirm_delete(
                                                                Some(ask_delete_id.clone()),
                                                            );
                                                            cx.notify();
                                                        })
                                                    }),
                                            ),
                                    )
                                }),
                        )
                        .when_some(pause_reason, |el, reason| {
                            el.child(tag(
                                "automation-header-pause-reason",
                                format!("Paused: {reason}"),
                                palette.amber,
                            ))
                        })
                        .children(self.automation_runs(item, cx))
                        .when(confirming, |el| {
                            el.child(
                                row()
                                    .w_full()
                                    .flex_wrap()
                                    .gap_2()
                                    .pt(px(2.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.))
                                            .text_color(rgb(palette.muted))
                                            .child(a11y_text(
                                                "automation-delete-confirm-prompt",
                                                "Delete this automation? The thread and its history stay as an ordinary thread.",
                                            )),
                                    )
                                    .child(
                                        toned_button(
                                            "automation-delete-confirm",
                                            "Delete automation",
                                            Tone::Filled,
                                        )
                                        .h(px(24.))
                                        .text_color(rgb(palette.red))
                                        .disabled(!can_delete)
                                        .when(can_delete, |el| {
                                            el.on_activate(cx, move |this, _, cx| {
                                                this.delete_automation(
                                                    confirm_delete_id.clone(),
                                                    cx,
                                                )
                                            })
                                        }),
                                    )
                                    .child(
                                        button("automation-delete-cancel", "Cancel")
                                            .h(px(24.))
                                            .on_activate(cx, |this, _, cx| {
                                                this.automations.set_confirm_delete(None);
                                                cx.notify();
                                            }),
                                    ),
                            )
                        })
                        .when_some(note, |el, (message, is_error)| {
                            el.child(
                                tag(
                                    "automation-header-note-text",
                                    message,
                                    if is_error {
                                        palette.red
                                    } else {
                                        palette.subtle
                                    },
                                )
                                .id("automation-header-note")
                                .role(if is_error { Role::Alert } else { Role::Status })
                                .audited(),
                            )
                        }),
                )
                .into_any_element(),
        )
    }
}
