use super::*;
use plait_client::{
    automation_form::{
        MissedRun, POLICY_UNAVAILABLE_ERROR, ScheduleKind, TargetKind, today_date_in_time_zone,
    },
    automations::AutomationItem,
    host::{
        RecordKind, RecordState, ThinkingLevel, TurnRecord,
        automations::{
            LastResult, OccurrenceOutcome, Schedule, State, Summary, automation_id_for_request,
        },
        harness::ThreadHarness,
        policy::CommandPolicy as HostCommandPolicy,
    },
    machines::MachineId,
    session::Journal,
};
use serde_json::{Value, json};
use std::{
    io::Write,
    os::unix::{fs::PermissionsExt, net::UnixListener},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn sample_automations(repository: &Path) -> Vec<AutomationItem> {
    let now = now_ms();
    let mut active = AutomationItem::from_summary(Summary {
        id: "auto-active".into(),
        name: "Daily dependency check".into(),
        schedule: Schedule::Weekdays {
            time: "09:00".into(),
            time_zone: "America/New_York".into(),
        },
        target_path: repository.to_path_buf(),
        state: State::Active,
        next_run: Some(now + 3 * 3_600_000),
        last_result: Some(LastResult {
            due: now - 15 * 60_000,
            outcome: OccurrenceOutcome::Queued,
            detail: None,
        }),
        pause_reason: None,
        error: None,
        thread_id: Some(THREAD.into()),
    });
    active.thread_id = Some(THREAD.into());

    let mut paused = AutomationItem::from_summary(Summary {
        id: "auto-paused".into(),
        name: "Nightly test sweep".into(),
        schedule: Schedule::Daily {
            time: "22:00".into(),
            time_zone: "UTC".into(),
        },
        target_path: repository.to_path_buf(),
        state: State::Paused,
        next_run: None,
        last_result: Some(LastResult {
            due: now - 3 * 3_600_000,
            outcome: OccurrenceOutcome::Paused,
            detail: Some("target missing".into()),
        }),
        pause_reason: None,
        error: None,
        thread_id: Some("thr_0c44a9d1".into()),
    });
    paused.thread_id = Some("thr_0c44a9d1".into());
    paused.pause_reason = Some("target missing".into());

    let preparing = AutomationItem::from_summary(Summary {
        id: "auto-preparing".into(),
        name: "Weekly changelog".into(),
        schedule: Schedule::Weekly {
            days: vec![1],
            time: "10:00".into(),
            time_zone: "UTC".into(),
        },
        target_path: repository.to_path_buf(),
        state: State::Preparing,
        next_run: None,
        last_result: None,
        pause_reason: None,
        error: None,
        thread_id: None,
    });

    let mut failed = AutomationItem::from_summary(Summary {
        id: "auto-failed".into(),
        name: "Docs link check".into(),
        schedule: Schedule::Hourly {
            minute: 15,
            time_zone: "UTC".into(),
        },
        target_path: repository.join("docs"),
        state: State::Failed,
        next_run: None,
        last_result: None,
        pause_reason: None,
        error: None,
        thread_id: None,
    });
    failed.error = Some("This folder is inside a Git project. Choose the project instead.".into());

    vec![active, paused, preparing, failed]
}

pub(super) fn scenes(
    repository: &Path,
    output: Option<&Path>,
    suffix: &str,
    width: f32,
    height: f32,
) {
    let mut h = Harness::with_host(repository, output, width, height, None);
    h.connect(repository, false);
    h.update(|p, _, cx| {
        p.sidebar = true;
        p.automations
            .set_for_test(true, sample_automations(repository));
        p.rebuild_projects(cx);
        p.navigation.invalidate_rows();
    });
    capture_both(&mut h, &format!("automations-{suffix}"));
    card_scenes(&mut h, repository, suffix);
    runs_scenes(&mut h, repository, suffix);

    // Empty automation creation form (dark and light, wide and narrow).
    h.update(|p, w, cx| {
        p.open_automation_form(w, cx);
        if let Some(form) = &mut p.automation_form {
            form.command_policy = Some(plait_client::host::policy::CommandPolicy::Sandboxed);
            form.time_zone
                .update(cx, |field, cx| field.set_text("America/New_York", cx));
            form.once_date
                .update(cx, |field, cx| field.set_text("2026-06-01", cx));
        }
    });
    capture_both(&mut h, &format!("automation-form-empty-{suffix}"));

    // The lists a schedule is chosen from: times, and time zones searched.
    h.update(|p, w, cx| {
        p.anchor_next("automation-time");
        p.open_automation_schedule_picker(crate::ui::automation_form::ScheduleField::Time, w, cx);
    });
    capture_both(&mut h, &format!("automation-form-time-list-{suffix}"));
    h.update(|p, w, cx| {
        p.close_overlay(true, w, cx);
        p.anchor_next("automation-tz");
        p.open_automation_schedule_picker(crate::ui::automation_form::ScheduleField::Zone, w, cx);
    });
    set_query(&mut h, "new");
    capture_both(&mut h, &format!("automation-form-zone-list-{suffix}"));
    h.update(|p, w, cx| p.close_overlay(true, w, cx));

    // A plain folder worked in place, with the options for a missed run open.
    h.update(|p, _, cx| {
        if let Some(form) = &mut p.automation_form {
            form.target_kind = TargetKind::Directory;
            form.directory
                .update(cx, |field, cx| field.set_text("/srv/notes", cx));
            form.options_open = true;
            form.missed = MissedRun::Skip;
            form.scroll.scroll_to_bottom();
        }
    });
    h.draw();
    capture_both(&mut h, &format!("automation-form-options-{suffix}"));

    // Form prefilled from the open thread (dark and light, wide and narrow).
    h.change_snapshot(|snapshot| {
        if let Some(last_user) = snapshot
            .messages
            .iter_mut()
            .rev()
            .find(|m| m.role == MessageRole::User)
        {
            last_user.text = "Audit Cargo.toml for outdated dependencies and summarize any security advisories.\nDo not edit files unless a patch version is backward compatible.".into();
        }
    });
    h.update(|p, w, cx| {
        p.close_automation_form(false, w, cx);
        p.open_automation_form_from_thread(THREAD.into(), w, cx);
        if let Some(form) = &mut p.automation_form {
            form.command_policy = Some(plait_client::host::policy::CommandPolicy::Sandboxed);
            form.time_zone
                .update(cx, |field, cx| field.set_text("America/New_York", cx));
            form.once_date
                .update(cx, |field, cx| field.set_text("2026-06-01", cx));
        }
    });
    capture_both(&mut h, &format!("automation-form-prefilled-{suffix}"));

    // Editing a saved automation: its place and harness are fixed.
    let folder = repository.join("notes");
    h.update(|p, w, cx| {
        p.close_automation_form(false, w, cx);
        p.automations
            .set_for_test(true, vec![editable_automation(&folder)]);
        p.open_automation_edit("auto-edit".into(), w, cx);
        if let Some(form) = &mut p.automation_form {
            form.command_policy = Some(plait_client::host::policy::CommandPolicy::Trusted);
        }
    });
    capture_both(&mut h, &format!("automation-form-edit-{suffix}"));

    // A draft Pi proposed in the thread, then the form it opens.
    h.update(|p, w, cx| p.close_automation_form(false, w, cx));
    h.change_snapshot(add_draft_call);
    capture_both(&mut h, &format!("automation-draft-card-{suffix}"));
    h.update(|p, w, cx| {
        let draft = plait_client::automation_form::parse_draft(DRAFT_ARGUMENTS).unwrap();
        p.open_automation_form_from_draft(THREAD.into(), draft, w, cx);
        if let Some(form) = &mut p.automation_form {
            form.command_policy = Some(plait_client::host::policy::CommandPolicy::Sandboxed);
        }
    });
    capture_both(&mut h, &format!("automation-form-draft-{suffix}"));
}

/// One automation per state its thread can be in, then the ones with no
/// thread to read: preparing, and a set-up that failed.
fn state_automations(repository: &Path, now: u64) -> (Vec<AutomationItem>, Vec<ThreadSummary>) {
    use ThreadStatus::*;
    let rows = [
        (
            "working",
            "Review open pull requests",
            Running,
            State::Active,
        ),
        (
            "approval",
            "Dependency check",
            AwaitingApproval,
            State::Active,
        ),
        ("errored", "Nightly test sweep", Error, State::Active),
        (
            "interrupted",
            "Sync the style guide",
            Interrupted,
            State::Active,
        ),
        ("unread", "Weekly digest", Idle, State::Active),
        ("idle", "Release notes draft", Idle, State::Active),
        ("paused", "Morning triage", Idle, State::Paused),
    ];
    let mut threads = Vec::new();
    let mut items: Vec<_> = rows
        .into_iter()
        .enumerate()
        .map(|(index, (key, name, status, state))| {
            let thread_id = format!("auto-thread-{key}");
            threads.push(ThreadSummary {
                id: thread_id.clone(),
                checkout: repository.to_path_buf(),
                model: choice(),
                title: Some(name.into()),
                status,
                created_at: Some(now - 86_400_000),
                updated_at: Some(now - (index as u64 + 2) * 60_000),
                harness: Some(HarnessId::Pi),
                ..Default::default()
            });
            let mut item = editable_automation(repository);
            item.summary.id = format!("auto-{key}");
            item.summary.name = name.into();
            item.summary.state = state;
            item.summary.schedule = Schedule::Weekdays {
                time: "09:00".into(),
                time_zone: "America/New_York".into(),
            };
            item.summary.next_run =
                (state == State::Active).then_some(now + (index as u64 + 1) * 3_600_000);
            item.summary.last_result = Some(LastResult {
                due: now - (index as u64 + 2) * 60_000,
                outcome: OccurrenceOutcome::Queued,
                detail: None,
            });
            item.summary.thread_id = Some(thread_id.clone());
            item.thread_id = Some(thread_id);
            item
        })
        .collect();
    items[5].summary.last_result = Some(LastResult {
        due: now - 3 * 3_600_000,
        outcome: OccurrenceOutcome::Skipped,
        detail: Some("The last run is still going.".into()),
    });
    items[6].pause_reason = Some("The project folder is missing.".into());
    items[6].summary.last_result = Some(LastResult {
        due: now - 26 * 3_600_000,
        outcome: OccurrenceOutcome::Missed,
        detail: None,
    });
    let mut samples = sample_automations(repository).into_iter().skip(2);
    let (preparing, mut failed) = (samples.next().unwrap(), samples.next().unwrap());
    failed.definition = editable_automation(repository).definition;
    items.extend([preparing, failed]);
    (items, threads)
}

fn run_record(request: &str, outcome: plait_client::host::TurnOutcome) -> TurnRecord {
    TurnRecord {
        id: format!("rec-{request}"),
        request_ids: vec![request.into()],
        request_ids_offset: 0,
        request_ids_total: 1,
        kind: RecordKind::Turn,
        undoes: None,
        outcome: Some(outcome),
        state: RecordState::Ready,
        head_moved: false,
        after_restart: false,
        paths: Vec::new(),
        paths_offset: 0,
        paths_total: 0,
        not_covered: Vec::new(),
        not_covered_offset: 0,
        not_covered_total: 0,
        created_at: 0,
    }
}

/// The Runs list at the top of the open automation's thread: closed, then
/// open with a run that can be opened, runs whose turns are not loaded, a
/// skip and a miss.
fn runs_scenes(h: &mut Harness, repository: &Path, suffix: &str) {
    use plait_client::{
        automations::Detail,
        host::{
            TurnOutcome,
            automations::{Automation, DetailReply, Occurrence, Target},
        },
    };
    const HOUR: u64 = 3_600_000;
    let now = now_ms();
    let receipt = |id: &str, age: u64, outcome, detail: Option<&str>| Occurrence {
        automation_id: None,
        request_id: id.into(),
        revision: None,
        due: now - age,
        outcome,
        detail: detail.map(str::to_owned),
    };
    let mut definition = editable_automation(repository).definition.unwrap();
    definition.name = "Daily dependency check".into();
    definition.target = Target::Project {
        checkout: repository.to_path_buf(),
    };
    definition.schedule = Schedule::Weekdays {
        time: "09:00".into(),
        time_zone: "America/New_York".into(),
    };
    let reply = DetailReply {
        automation: Automation {
            id: "auto-active".into(),
            thread_id: Some(THREAD.into()),
            definition,
            revision: Some(1),
            state: State::Active,
            pause_reason: None,
            cursor: now,
            missed_count: 1,
            admission_request_id: None,
            error: None,
        },
        occurrences: vec![
            receipt("run-today", HOUR / 4, OccurrenceOutcome::Queued, None),
            receipt(
                "run-skipped",
                24 * HOUR,
                OccurrenceOutcome::Skipped,
                Some("Checkout is busy."),
            ),
            receipt("run-failed", 48 * HOUR, OccurrenceOutcome::Queued, None),
            receipt("run-missed", 72 * HOUR, OccurrenceOutcome::Missed, None),
            receipt("run-older", 96 * HOUR, OccurrenceOutcome::Queued, None),
        ],
    };
    // The newest run sent the open thread's first message.
    h.change_snapshot(|snapshot| snapshot.messages[0].id = "request-run-today".into());
    let mut earlier = None;
    h.update(|p, _, cx| {
        let epoch = p.automations.epoch;
        assert!(p.automations.apply_detail(epoch, Detail::worded(reply)));
        earlier = Some(std::mem::replace(
            &mut p.workspace.turn_records.data,
            Arc::new(vec![
                run_record("run-today", TurnOutcome::Finished),
                run_record("run-failed", TurnOutcome::Failed),
            ]),
        ));
        cx.notify();
    });
    capture_both(h, &format!("automation-runs-closed-{suffix}"));
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-runs-closed");
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Runs, 5. 1 skipped, 1 missed")
        }));
        assert!(!frame.has_node(Role::ListItem, |_| true));
    }

    h.update(|p, _, cx| {
        p.automations.toggle_runs("auto-active");
        cx.notify();
    });
    capture_both(h, &format!("automation-runs-open-{suffix}"));
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-runs-open");
        assert!(frame.has_node(Role::List, |node| {
            node.label.as_deref() == Some("Runs, newest first")
        }));
        let has = |role, ending: &str| {
            frame.has_node(role, |node| {
                node.label
                    .as_deref()
                    .is_some_and(|label| label.ends_with(ending))
            })
        };
        // Only the run whose message is loaded offers to open it.
        assert!(has(Role::Button, ". Started. Turn finished. Open this run"));
        assert!(has(Role::ListItem, ". Started. Turn failed"));
        assert!(has(Role::ListItem, ". Skipped: Checkout is busy."));
        assert!(has(Role::ListItem, ". Missed"));
        // No record is loaded for the oldest run, so nothing is said of its end.
        assert!(has(Role::ListItem, ". Started"));

        let run = frame
            .nodes
            .iter()
            .find(|node| {
                node.label
                    .as_deref()
                    .is_some_and(|label| label.ends_with("Open this run"))
            })
            .expect("a run that opens")
            .bounds
            .center();
        h.update(|p, _, _| p.workspace.live_scroll.scroll_to_end());
        h.draw();
        for event in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position: run,
                click_count: 1,
                ..Default::default()
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position: run,
                click_count: 1,
                ..Default::default()
            }),
        ] {
            h.pointer(event);
        }
        h.update(|p, _, _| {
            let row = p.workspace.live_layout.row_of_message["request-run-today"];
            assert_eq!(p.workspace.live_scroll.logical_scroll_top().item_ix, row);
        });
    }

    // Leave the thread as the scenes after this one expect it.
    h.change_snapshot(|snapshot| snapshot.messages[0].id = "m1".into());
    h.update(|p, _, cx| {
        p.workspace.turn_records.data = earlier.take().unwrap();
        p.automations
            .set_for_test(true, sample_automations(repository));
        p.automations.runs_open = None;
        p.workspace.live_scroll.scroll_to_end();
        cx.notify();
    });
}

/// The folded project, the section header and `New automation…` come first.
const WORKING_ROW: usize = 3;
#[cfg(debug_assertions)]
const CARD_ROWS: usize = WORKING_ROW + 9;

/// Scrolls the sidebar so `row` is its first drawn row, where there is room to.
fn reveal(h: &mut Harness, row: usize) {
    h.update(|p, _, cx| {
        p.navigation.scroll.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        });
        cx.notify();
    });
    h.draw();
}

fn card_scenes(h: &mut Harness, repository: &Path, suffix: &str) {
    let (items, threads) = state_automations(repository, now_ms());
    let project = repository.to_path_buf();
    h.update(|p, _, cx| {
        p.host.connection.threads_mut().extend(threads);
        p.preferences
            .value
            .navigation
            .unread
            .insert("auto-thread-unread".into());
        p.automations.set_for_test(true, items);
        p.rebuild_projects(cx);
        // The cards are the subject; their threads are also listed above.
        p.set_project_collapsed(project, true);
        p.navigation.invalidate_rows();
    });
    capture_both(h, &format!("automation-cards-{suffix}"));
    #[cfg(debug_assertions)]
    {
        // The list draws only the rows in view, so read it a few rows at a time.
        let (mut cards, mut lines, mut run_now) = (Vec::new(), Vec::new(), false);
        for row in (0..CARD_ROWS).step_by(2) {
            reveal(h, row);
            let frame = h.draw_a11y();
            frame.assert_no_duplicates("automation-cards");
            for node in &frame.nodes {
                match node.role {
                    Role::TreeItem => cards.extend(node.label.clone()),
                    Role::Label => lines.extend(node.value.clone()),
                    Role::Button => run_now |= node.label.as_deref() == Some("Run now"),
                    _ => {}
                }
            }
        }
        for expected in [
            "Review open pull requests · Working. Weekdays at 09:00",
            "Dependency check · Needs approval",
            "Nightly test sweep · Failed",
            "Sync the style guide · Interrupted",
            "Weekly digest · Done",
            "Release notes draft · Done",
            "Morning triage · Done. Paused: The project folder is missing.",
            "Weekly changelog · Preparing",
            "Docs link check · Failed. This folder is inside a Git project.",
        ] {
            assert!(
                cards.iter().any(|label| label.contains(expected)),
                "missing automation card: {expected}"
            );
        }
        // The host's `queued` receipt reads as a run that started.
        for expected in [
            "Started 2m ago",
            "Skipped: The last run is still going. · 3h ago",
            "Missed 1d ago",
        ] {
            assert!(
                lines.iter().any(|line| line == expected),
                "missing latest run: {expected}"
            );
        }
        assert!(
            !run_now,
            "no automation's thread is open, so only a menu offers Run now"
        );
    }

    reveal(h, WORKING_ROW);
    h.update(|p, w, cx| p.open_row_menu("automation:auto-working".into(), w, cx));
    capture_both(h, &format!("automation-card-menu-{suffix}"));
    #[cfg(debug_assertions)]
    assert_card_menu(h, &["Run now", "Pause", "Edit…", "Delete…"]);
    h.update(|p, _, _| p.navigation.menu = None);
    reveal(h, WORKING_ROW + 6);
    h.update(|p, w, cx| p.open_row_menu("automation:auto-paused".into(), w, cx));
    h.draw();
    #[cfg(debug_assertions)]
    assert_card_menu(h, &["Run now", "Resume", "Edit…", "Delete…"]);

    // A set-up that failed opens its menu, having no thread to open.
    h.update(|p, _, _| p.navigation.menu = None);
    reveal(h, WORKING_ROW + 8);
    h.update(|p, w, cx| {
        p.open_automation("auto-failed".into(), w, cx);
        assert_eq!(p.navigation.menu.as_deref(), Some("automation:auto-failed"));
    });
    h.capture(&format!("automation-card-menu-failed-{suffix}"));
    #[cfg(debug_assertions)]
    assert_card_menu(h, &["Edit and try again…", "Delete…"]);

    // Delete… asks under the card when its thread is not the open one.
    h.update(|p, _, cx| {
        p.navigation.menu = None;
        p.automations.set_confirm_delete(Some("auto-idle".into()));
        p.navigation.invalidate_rows();
        cx.notify();
    });
    reveal(h, WORKING_ROW + 5);
    h.capture(&format!("automation-card-delete-{suffix}"));
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        for label in ["Delete", "Cancel"] {
            assert!(
                frame.has_node(Role::Button, |node| node.label.as_deref() == Some(label)),
                "missing delete confirmation: {label}"
            );
        }
    }

    // Edit and try again… opens a new form with the failed set-up's settings.
    h.update(|p, w, cx| {
        p.automations.set_confirm_delete(None);
        p.open_automation_retry("auto-failed".into(), w, cx);
        let form = p.automation_form.as_ref().expect("retry form");
        assert_eq!(form.editing, None);
        assert_eq!(form.replaces.as_deref(), Some("auto-failed"));
        assert_eq!(form.name.read(cx).text(), "Morning notes");
        p.close_automation_form(false, w, cx);
        // Leave the sidebar as the scenes after this one expect it.
        p.host
            .connection
            .threads_mut()
            .retain(|thread| !thread.id.starts_with("auto-thread-"));
        p.automations
            .set_for_test(true, sample_automations(repository));
        p.rebuild_projects(cx);
        p.set_project_collapsed(repository.to_path_buf(), false);
        p.navigation.scroll.scroll_to(ListOffset::default());
        p.navigation.invalidate_rows();
    });
}

#[cfg(debug_assertions)]
fn assert_card_menu(h: &mut Harness, labels: &[&str]) {
    let frame = h.draw_a11y();
    frame.assert_no_duplicates("automation-card-menu");
    let window = h
        .window
        .update(&mut h.cx, |_, window, _| window.viewport_size())
        .unwrap();
    for &label in labels {
        assert!(
            frame.has_node(Role::Button, |node| {
                node.label.as_deref() == Some(label)
                    && node.bounds.size.height > px(0.)
                    && node.bounds.top() >= px(0.)
                    && node.bounds.bottom() <= window.height
            }),
            "missing card menu action within the window: {label}"
        );
    }
}

const DRAFT_ARGUMENTS: &str = r#"{"name":"Weekday standup notes","instructions":"Read yesterday's commits and open pull requests, then write three short standup bullets.","schedule":{"kind":"weekdays","time":"08:45","timeZone":"America/New_York"},"catch_up_minutes":60}"#;

fn add_draft_call(snapshot: &mut Snapshot) {
    snapshot.status = ThreadStatus::Idle;
    snapshot.live_text.clear();
    snapshot.tools.push(super::tool(
        "draft-1",
        "draft_automation",
        ToolStatus::Done,
        DRAFT_ARGUMENTS,
        "Draft ready for review: \"Weekday standup notes\". Nothing is scheduled.",
    ));
}

/// The section header follows a project, so it draws its divider. It must
/// end above **New automation…**, or their hover highlights overlap.
#[cfg(debug_assertions)]
fn assert_header_clears_new_row(frame: &crate::ui::a11y::A11yFrame) {
    let find = |matches: &dyn Fn(&str) -> bool| {
        frame
            .nodes
            .iter()
            .find(|node| node.role == Role::TreeItem && node.label.as_deref().is_some_and(matches))
            .map(|node| node.bounds)
    };
    let project = find(&|label| label.contains(" project, ")).expect("project row");
    let header = find(&|label| label.starts_with("Automations section")).expect("header");
    let new_row = find(&|label| label == "New automation…").expect("new automation row");
    // A project above means the header draws its divider, the case that overlapped.
    assert!(
        project.bottom() <= header.top(),
        "{project:?} over {header:?}"
    );
    assert!(
        header.bottom() <= new_row.top(),
        "automations header {header:?} overlaps New automation {new_row:?}"
    );
}

#[core::prelude::v1::test]
fn automations_sidebar_and_thread_header_draw_cleanly() {
    if !isolated("automations::automations_sidebar_and_thread_header_draw_cleanly") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-automations-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repository, None, 1380., 860., None);
    h.connect(&repository, false);
    h.update(|p, _, cx| {
        p.sidebar = true;
        p.rebuild_projects(cx);
    });
    h.draw();

    // Older hosts hide the Automations section completely.
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automations-hidden");
        assert!(!frame.has_node(Role::TreeItem, |node| {
            node.label
                .as_deref()
                .is_some_and(|label| label.starts_with("Automations section"))
        }));
        assert!(!frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Run now")
        }));
    }

    // Supported hosts show the section, all four states, and the selected thread's header.
    let items = sample_automations(&repository);
    h.update(|p, _, _| {
        p.automations.set_for_test(true, items);
        p.navigation.invalidate_rows();
    });
    h.draw();

    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automations-visible");
        assert!(frame.has_node(Role::TreeItem, |node| {
            node.label
                .as_deref()
                .is_some_and(|label| label.starts_with("Automations section"))
        }));
        // A card states its thread's state; Paused is said with the schedule.
        for expected in [
            "Daily dependency check · Working. Weekdays at 09:00",
            "Nightly test sweep · Ready. Paused: target missing. Daily at 22:00",
            "Weekly changelog · Preparing",
            "Docs link check · Failed. This folder is inside a Git project.",
        ] {
            assert!(
                frame.has_node(Role::TreeItem, |node| {
                    node.label
                        .as_deref()
                        .is_some_and(|label| label.contains(expected))
                }),
                "missing automation card: {expected}"
            );
        }
        for label in ["Run now", "Pause"] {
            assert!(
                frame.has_node(Role::Button, |node| node.label.as_deref() == Some(label)),
                "missing automation header control: {label}"
            );
        }
        assert_header_clears_new_row(&frame);
    }

    h.update(|p, _, _| {
        p.automations.set_confirm_delete(Some("auto-failed".into()));
        p.automations
            .set_note("auto-failed".into(), "Delete refused".into(), true);
        p.navigation.invalidate_rows();
    });
    h.draw();
    #[cfg(debug_assertions)]
    assert!(
        h.draw_a11y()
            .has_node(Role::Label, |node| node.value.as_deref()
                == Some("Delete refused"))
    );

    // Delete asks for confirmation; Escape cancels without deleting.
    h.update(|p, _, _| {
        p.automations.set_confirm_delete(Some("auto-active".into()));
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automations-delete-confirm");
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Delete automation")
        }));
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Cancel")
        }));
    }

    h.keystroke("escape");
    h.update(|p, _, _| {
        assert!(p.automations.confirm_delete.is_none());
        assert_eq!(p.automations.items.len(), 4);
    });

    // Deleting an automation leaves its thread selected as an ordinary thread.
    h.update(|p, _, _| {
        let epoch = p.automations.epoch;
        assert!(p.automations.apply_deleted(epoch, "auto-active"));
        p.navigation.invalidate_rows();
    });
    h.draw();
    h.update(|p, _, _| {
        assert_eq!(p.host.thread.selected.as_deref(), Some(THREAD));
        assert!(p.automations.by_thread(THREAD).is_none());
    });
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automations-after-delete");
        assert!(!frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Run now")
        }));
    }

    drop(h);
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        scenes(&repository, output.as_deref(), suffix, width, height);
    }
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn automation_form_entry_points_validation_and_prefill() {
    if !isolated("automations::automation_form_entry_points_validation_and_prefill") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoform-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repository, None, 1380., 860., None);
    h.connect(&repository, false);
    h.update(|p, w, cx| {
        p.sidebar = true;
        p.rebuild_projects(cx);
        // When automations are unsupported, entry points stay hidden and opening is a no-op.
        let items = p.command_items(w, cx);
        assert!(
            !items
                .iter()
                .any(|item| item.title.as_ref() == "New automation…")
        );
        assert!(
            !items
                .iter()
                .any(|item| item.title.as_ref() == "Make automation from this thread")
        );
        p.open_automation_form(w, cx);
        assert!(p.automation_form.is_none());
        p.open_automation_form_from_thread(THREAD.into(), w, cx);
        assert!(p.automation_form.is_none());
        p.open_row_menu(THREAD.into(), w, cx);
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(!frame.has_node(Role::TreeItem, |node| {
            node.label.as_deref() == Some("New automation…")
        }));
        assert!(!frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Make automation from this thread")
        }));
    }

    // With none yet, the sidebar has no section; the palette still creates and refreshes.
    h.update(|p, w, cx| {
        p.navigation.menu = None;
        p.automations.set_for_test(true, Vec::new());
        p.navigation.invalidate_rows();
        let items = p.command_items(w, cx);
        for title in ["New automation…", "Refresh automations"] {
            assert!(items.iter().any(|item| item.title.as_ref() == title));
        }
        assert!(
            items.iter().any(
                |item| item.title.as_ref() == "Make automation from this thread" && item.enabled
            )
        );
        assert!(
            !items
                .iter()
                .any(|item| item.title.as_ref() == "Edit this automation…")
        );
        p.open_row_menu(THREAD.into(), w, cx);
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-entry-points");
        assert!(!frame.has_node(Role::TreeItem, |node| {
            node.label.as_deref() == Some("New automation…")
        }));
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Make automation from this thread")
        }));
    }
    // Once one exists the section shows its New row, and its thread's palette offers Edit.
    h.update(|p, w, cx| {
        p.navigation.menu = None;
        p.automations
            .set_for_test(true, sample_automations(&repository));
        p.navigation.invalidate_rows();
        let items = p.command_items(w, cx);
        assert!(
            items
                .iter()
                .any(|item| { item.title.as_ref() == "Edit this automation…" })
        );
    });
    h.draw();
    #[cfg(debug_assertions)]
    assert!(h.draw_a11y().has_node(Role::TreeItem, |node| {
        node.label.as_deref() == Some("New automation…")
    }));
    h.update(|p, _, _| {
        p.automations.set_for_test(true, Vec::new());
        p.navigation.invalidate_rows();
    });

    // Empty form opens, validates inline on submit, and closes on Escape.
    h.update(|p, w, cx| {
        p.open_automation_form(w, cx);
        assert!(p.automation_form.is_some());
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-empty");
        assert!(frame.has_node(Role::Dialog, |node| {
            node.label.as_deref() == Some("New automation")
        }));
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Create")
        }));
        // A schedule that reads shows its next three runs under the preview.
        let next = frame
            .nodes
            .iter()
            .filter_map(|node| node.value.as_deref())
            .find(|text| text.starts_with("Next: "))
            .expect("the next runs are shown");
        assert_eq!(next.matches(" · ").count(), 2, "{next}");
        assert_eq!(next.matches(" at ").count(), 3, "{next}");
    }

    // A one-time schedule in the past says it would not run.
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        form.schedule_kind = ScheduleKind::Once;
        form.once_date
            .update(cx, |field, cx| field.set_text("2020-01-01", cx));
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-past-once");
        assert!(frame.nodes.iter().any(|node| {
            node.value.as_deref() == Some("That time has passed, so this would not run.")
        }));
        assert!(!frame.nodes.iter().any(|node| {
            node.value
                .as_deref()
                .is_some_and(|text| text.starts_with("Next: "))
        }));
    }
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        form.schedule_kind = ScheduleKind::Weekdays;
        cx.notify();
    });

    // The form opens in the instructions, names its machine, and reads the
    // automation back. The name follows the instructions until it is typed.
    let mut machine = String::new();
    h.update(|p, w, cx| {
        machine = p.machine_name();
        let form = p.automation_form.as_ref().expect("form open");
        assert!(form.instructions.focus_handle(cx).is_focused(w));
        assert_eq!(form.name.read(cx).text(), "");
        form.instructions.update(cx, |editor, cx| {
            editor.restore_draft(
                "Check the docs for broken links. Reply with a list.".into(),
                0,
                None,
                cx,
            );
        });
    });
    h.draw();
    h.update(|p, _, cx| {
        let form = p.automation_form.as_ref().expect("form open");
        assert_eq!(form.name.read(cx).text(), "Check the docs for broken links");
        form.instructions.update(cx, |editor, cx| {
            editor.restore_draft("Sweep the tests nightly.".into(), 0, None, cx);
        });
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-schedule");
        let texts: Vec<&str> = frame
            .nodes
            .iter()
            .filter_map(|node| node.value.as_deref())
            .collect();
        assert!(
            texts.contains(&format!("On {machine}").as_str()),
            "{texts:?}"
        );
        // The schedule is stated once, under When, and no summary restates it.
        assert!(
            !texts.iter().any(|text| text.contains("will work in")),
            "{texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|text| text.starts_with("Weekdays at 09:00")),
            "{texts:?}"
        );
    }
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        assert_eq!(form.name.read(cx).text(), "Sweep the tests nightly");
        form.name
            .update(cx, |field, cx| field.set_text("Nightly sweep", cx));
    });
    h.draw();
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        form.instructions.update(cx, |editor, cx| {
            editor.restore_draft("Something else entirely.".into(), 0, None, cx);
        });
        // A plain folder is worked in place.
        form.target_kind = TargetKind::Directory;
        form.directory
            .update(cx, |field, cx| field.set_text("/srv/notes", cx));
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(
            frame.nodes.iter().any(|node| node
                .value
                .as_deref()
                .is_some_and(|text| text.starts_with("For a plain folder"))),
            "the in-place hint is shown"
        );
    }
    // Options are folded at first. Each choice for a missed run sends one
    // catch-up window, and Custom sends what is typed.
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Options")
        }));
        assert!(!frame.has_node(Role::Tab, |node| {
            node.label.as_deref() == Some("Skip it")
        }));
    }
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        assert!(!form.options_open);
        assert_eq!(p.automation_form_input(cx).unwrap().catch_up, "");
        let form = p.automation_form.as_mut().expect("form open");
        form.options_open = true;
        form.catch_up
            .update(cx, |field, cx| field.set_text("45m", cx));
        // What is typed for Custom is not sent until Custom is chosen.
        assert_eq!(p.automation_form_input(cx).unwrap().catch_up, "");
        p.automation_form.as_mut().unwrap().missed = MissedRun::Skip;
        // Skip sends a minute: a window of 0 would miss every run.
        assert_eq!(p.automation_form_input(cx).unwrap().catch_up, "1m");
        p.automation_form.as_mut().unwrap().missed = MissedRun::Custom;
        assert_eq!(p.automation_form_input(cx).unwrap().catch_up, "45m");
        p.automation_form
            .as_ref()
            .unwrap()
            .scroll
            .scroll_to_bottom();
        cx.notify();
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-options");
        for label in ["Start if under 12 hours late", "Skip it", "Custom…"] {
            assert!(
                frame.has_node(Role::Tab, |node| node.label.as_deref() == Some(label)),
                "{label}"
            );
        }
    }
    // A typed window of 0 is saved as asked, with a warning of what it does.
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        form.catch_up
            .update(cx, |field, cx| field.set_text("0", cx));
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.nodes.iter().any(|node| {
            node.value.as_deref() == Some(plait_client::automation_form::ZERO_CATCH_UP_WARNING)
        }));
    }
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().expect("form open");
        assert_eq!(form.name.read(cx).text(), "Nightly sweep");
        // Back to an empty form for the checks below.
        form.missed = MissedRun::Default;
        form.options_open = false;
        form.catch_up.update(cx, |field, cx| field.set_text("", cx));
        form.target_kind = TargetKind::Project;
        form.name.update(cx, |field, cx| field.set_text("", cx));
        form.instructions.update(cx, |editor, cx| {
            editor.restore_draft(String::new(), 0, None, cx);
        });
    });
    h.draw();

    h.update(|p, w, cx| {
        p.submit_automation_form(w, cx);
        assert!(p.automation_form.as_ref().is_some_and(|f| f.submitted_once));
        assert!(p.automation_form.as_ref().is_some_and(|f| !f.submitting));
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-validation-errors");
        assert!(frame.has_node(Role::Alert, |_| true));
    }

    h.keystroke("escape");
    h.update(|p, _, _| {
        assert!(p.automation_form.is_none());
    });

    // Make automation from this thread prefills project, harness, model, and last user message.
    h.update(|p, w, cx| {
        p.open_automation_form_from_thread(THREAD.into(), w, cx);
        let form = p.automation_form.as_ref().expect("prefilled form open");
        assert_eq!(form.project_checkout, repository);
        assert_eq!(form.harness, HarnessId::Pi);
        assert_eq!(form.model, Some(choice()));
        assert_eq!(form.caller_thread_id.as_deref(), Some(THREAD));
        assert_eq!(form.instructions.read(cx).saved_draft().0, "Go ahead.");
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-prefilled");
        assert!(frame.has_node(Role::Dialog, |node| {
            node.label.as_deref() == Some("Make automation from thread")
        }));
    }

    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

struct ScriptedAutomationHost {
    requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
    server: Option<std::thread::JoinHandle<()>>,
}

impl ScriptedAutomationHost {
    fn start(mut handle: impl FnMut(&Value) -> Value + Send + 'static) -> Self {
        let store = PathBuf::from(std::env::var_os("PLAIT_HOST_STORE").unwrap());
        std::fs::create_dir_all(&store).unwrap();
        std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o700)).unwrap();
        let socket = store.join("host.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
        listener.set_nonblocking(true).unwrap();

        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let server = std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("{error}"),
                };
                let Some(request) = scripted_request(&mut stream, Duration::from_secs(3)) else {
                    continue;
                };
                seen.lock().unwrap().push(request.clone());
                let reply = handle(&request);
                let _ = writeln!(stream, "{reply}");
            }
        });
        Self {
            requests,
            stop,
            server: Some(server),
        }
    }

    fn requests(&self) -> Vec<Value> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for ScriptedAutomationHost {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

fn wait_until(h: &mut Harness, condition: impl Fn(&Plait, &App) -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        h.settle();
        if h.window
            .update(&mut h.cx, |p, _, cx| condition(p, cx))
            .unwrap()
        {
            return;
        }
        assert!(Instant::now() < end, "automation form did not settle");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn attach_test_journal(h: &mut Harness) -> Arc<Journal> {
    let state_dir = PathBuf::from(std::env::var_os("PLAIT_DESKTOP_STATE_DIR").unwrap());
    let store = PathBuf::from(std::env::var_os("PLAIT_HOST_STORE").unwrap());
    let (journal, _) = Journal::open(&state_dir, store).unwrap();
    let attached = journal.clone();
    h.update(|p, _, _| {
        p.session.journal = Some(attached);
    });
    journal
}

fn open_filled_form(
    h: &mut Harness,
    name: &str,
    instructions: &str,
    policy: Option<HostCommandPolicy>,
) -> String {
    let mut bound_id = String::new();
    h.update(|p, w, cx| {
        p.open_automation_form(w, cx);
        let form = p.automation_form.as_mut().expect("form open");
        form.name.update(cx, |field, cx| field.set_text(name, cx));
        form.instructions.update(cx, |editor, cx| {
            editor.restore_draft(instructions.into(), 0, None, cx);
        });
        form.command_policy = policy;
        bound_id = form.request_id.clone();
    });
    bound_id
}

#[core::prelude::v1::test]
fn automation_form_reconnect_clears_submitting_and_allows_dismiss() {
    if !isolated("automations::automation_form_reconnect_clears_submitting_and_allows_dismiss") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-autoform-reconnect-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        // An error with no outcome, arriving after a reconnect: unconfirmed.
        Some("create_automation") => json!({
            "ok": false,
            "error": {"code": "internal", "message": "Connection lost."}
        }),
        Some("list_automations") => json!({"ok": true, "result": {"automations": []}}),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    let journal = attach_test_journal(&mut h);
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });

    let req_id = open_filled_form(
        &mut h,
        "Daily audit",
        "Check Cargo.toml",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.window
        .update(&mut h.cx, |p, w, cx| {
            p.submit_automation_form(w, cx);
            assert!(p.automation_form.as_ref().is_some_and(|f| f.submitting));
        })
        .unwrap();
    // Stop after the host receives Create, before GPUI applies its reply.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !host
        .requests()
        .iter()
        .any(|r| r["op"] == "create_automation")
    {
        assert!(Instant::now() < deadline, "expected create_automation");
        h.cx.background_executor().tick();
    }
    h.draw();
    h.cx.update_window(h.window.into(), |_, window, cx| {
        window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
    })
    .unwrap();
    h.update(|p, _, _| {
        assert!(p.automation_form.as_ref().is_some_and(|f| f.submitting));
        p.host.connection.epoch += 1;
    });

    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    h.update(|p, _, _| {
        let form = p.automation_form.as_ref().expect("form stays open");
        assert!(!form.submitting);
        assert_eq!(
            form.submit_error.as_ref().map(|(m, u)| (m.as_str(), *u)),
            Some((
                "Plait couldn't confirm this automation was created. Retry is safe.",
                true
            ))
        );
        assert_eq!(
            form.unconfirmed_attempt
                .as_ref()
                .map(|a| a.request_id.as_str()),
            Some(req_id.as_str())
        );
    });
    assert!(
        journal
            .automation_create(&MachineId::default(), &req_id)
            .unwrap()
            .is_some()
    );

    // Nothing is in flight now: click-outside, Escape, and Close must all work.
    super::settings_modal::click(&mut h, 12., 12.);
    h.update(|p, _, _| assert!(p.automation_form.is_none()));

    open_filled_form(
        &mut h,
        "Daily audit",
        "Check Cargo.toml",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.draw();
    h.keystroke("escape");
    h.update(|p, _, _| assert!(p.automation_form.is_none()));

    open_filled_form(
        &mut h,
        "Daily audit",
        "Check Cargo.toml",
        Some(HostCommandPolicy::Sandboxed),
    );
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-close-ready");
        let close = frame
            .nodes
            .iter()
            .find(|node| {
                node.role == Role::Button && node.label.as_deref() == Some("Close automation form")
            })
            .expect("close button");
        let center = close.bounds.center();
        super::settings_modal::click(&mut h, f32::from(center.x), f32::from(center.y));
        h.update(|p, _, _| assert!(p.automation_form.is_none()));
    }

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn automation_form_bound_id_retry_edit_choice_and_discard_flow() {
    if !isolated("automations::automation_form_bound_id_retry_edit_choice_and_discard_flow") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoform-retry-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let repo_str = repository.display().to_string();

    let mut create_calls = 0usize;
    let mut get_calls = 0usize;
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("create_automation") => {
            create_calls += 1;
            match create_calls {
                1..=3 | 5 | 6 => json!({
                    "ok": false,
                    "error": {"code": "internal", "message": "Database busy."}
                }),
                4 => json!({
                    "ok": true,
                    "result": {
                        "automation": {
                            "id": "auto_new",
                            "state": "preparing",
                            "admission_request_id": "automation-auto_new",
                            "cursor": 1735722000000u64,
                            "error": null
                        }
                    }
                }),
                _ => json!({
                    "ok": true,
                    "result": {
                        "automation": {
                            "id": "auto_after_not_found",
                            "state": "preparing",
                            "admission_request_id": "automation-auto_after_not_found",
                            "cursor": 1735722000000u64,
                            "error": null
                        }
                    }
                }),
            }
        }
        Some("get_automation") => {
            get_calls += 1;
            match get_calls {
                1 => json!({
                    "ok": false,
                    "error": {"code": "internal", "message": "Host restarting."}
                }),
                2 => json!({
                    "ok": true,
                    "result": {
                        "automation": {
                            "id": request["id"],
                            "state": "preparing",
                            "admission_request_id": "automation-found",
                            "cursor": 1735722000000u64,
                            "error": null,
                            "definition": {
                                "name": "Second audit",
                                "instructions": "Check deps",
                                "target": {"kind": "project", "checkout": repo_str},
                                "harness": "pi",
                                "provider": "openai-codex",
                                "model_id": "gpt-5.6-luna",
                                "approval": "auto",
                                "command_policy": "sandboxed",
                                "schedule": {"kind": "weekdays", "time": "09:00", "timeZone": "UTC"},
                                "catch_up_ms": 43200000
                            }
                        },
                        "occurrences": []
                    }
                }),
                _ => json!({
                    "ok": false,
                    "error": {"code": "not_found", "message": "Automation not found."}
                }),
            }
        }
        Some("list_automations") => json!({"ok": true, "result": {"automations": []}}),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    let journal = attach_test_journal(&mut h);
    let local = MachineId::default();
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });

    // 1. First create hits `internal` with no outcome -> treated as unconfirmed and persisted.
    let first_id = open_filled_form(
        &mut h,
        "Daily audit",
        "Check Cargo.toml",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.update(|p, w, cx| p.submit_automation_form(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    assert!(
        journal
            .automation_create(&local, &first_id)
            .unwrap()
            .is_some()
    );
    h.update(|p, _, _| {
        let form = p.automation_form.as_ref().unwrap();
        assert!(form.submit_error.as_ref().is_some_and(|(_, warn)| *warn));
        assert_eq!(
            form.unconfirmed_attempt
                .as_ref()
                .map(|a| a.request_id.as_str()),
            Some(first_id.as_str())
        );
    });

    // 2. Retrying without edits resends the exact same ID and definition.
    h.update(|p, w, cx| p.submit_automation_form(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    let creates: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|r| r["op"] == "create_automation")
        .collect();
    assert_eq!(creates.len(), 2);
    assert_eq!(creates[0]["request_id"], first_id);
    assert_eq!(creates[1]["request_id"], first_id);
    assert_eq!(creates[0]["definition"], creates[1]["definition"]);

    // 3. Editing after an unconfirmed attempt shows a clear choice before anything is sent.
    h.update(|p, w, cx| {
        let form = p.automation_form.as_ref().unwrap();
        form.name
            .update(cx, |field, cx| field.set_text("Renamed audit", cx));
        assert!(p.form_edited_after_unconfirmed(cx));
        // Cmd-Enter / submit does not send anything while the choice is pending.
        p.submit_automation_form(w, cx);
        assert!(!p.automation_form.as_ref().unwrap().submitting);
    });
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-unconfirmed-choice");
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Retry the previous attempt")
        }));
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Discard it and create with my changes")
        }));
    }
    assert_eq!(
        host.requests()
            .into_iter()
            .filter(|r| r["op"] == "create_automation")
            .count(),
        2
    );

    // 4. Choosing "Retry the previous attempt" resends the old persisted definition + old ID.
    h.update(|p, w, cx| p.retry_previous_automation_attempt(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    let creates: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|r| r["op"] == "create_automation")
        .collect();
    assert_eq!(creates.len(), 3);
    assert_eq!(creates[2]["request_id"], first_id);
    assert_eq!(creates[2]["definition"]["name"], "Daily audit");
    assert_eq!(creates[2]["definition"], creates[0]["definition"]);

    // 5. Discarding asks the host once with the old ID first; when host check fails,
    // warns plainly that a duplicate is possible before creating anything.
    h.update(|p, w, cx| p.discard_and_create_automation(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    let gets: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|r| r["op"] == "get_automation")
        .collect();
    assert_eq!(gets.len(), 1);
    assert_eq!(gets[0]["id"], automation_id_for_request(&first_id));
    assert_eq!(
        host.requests()
            .into_iter()
            .filter(|r| r["op"] == "create_automation")
            .count(),
        3
    );
    h.update(|p, _, _| {
        assert!(
            p.automation_form
                .as_ref()
                .unwrap()
                .unconfirmed_attempt
                .as_ref()
                .unwrap()
                .discard_warning
        );
    });
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-duplicate-warning");
        let alert = frame
            .nodes
            .iter()
            .find(|node| {
                node.role == Role::Alert
                    && node.path.contains("automation-unconfirmed-choice-banner")
            })
            .expect("duplicate warning alert");
        assert!(frame.has_node(Role::Label, |node| {
            node.path.starts_with(&alert.path)
                && node
                    .value
                    .as_deref()
                    .is_some_and(|v| v.contains("may create a duplicate"))
        }));
    }

    // Confirming discard after warning removes old entry, mints a fresh ID, and creates.
    h.update(|p, w, cx| p.discard_and_create_automation(w, cx));
    wait_until(&mut h, |p, _| p.automation_form.is_none());
    let creates: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|r| r["op"] == "create_automation")
        .collect();
    assert_eq!(creates.len(), 4);
    let new_id = creates[3]["request_id"].as_str().unwrap().to_owned();
    assert_ne!(new_id, first_id);
    assert_eq!(creates[3]["definition"]["name"], "Renamed audit");
    // Both discarded and resolved entries are removed from automation-creates.
    assert_eq!(journal.automation_create(&local, &first_id).unwrap(), None);
    assert_eq!(journal.automation_create(&local, &new_id).unwrap(), None);

    // 6. Discarding when the host reports the old ID ALREADY exists does not create a duplicate.
    let second_id = open_filled_form(
        &mut h,
        "Second audit",
        "Check deps",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.update(|p, w, cx| p.submit_automation_form(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    h.update(|p, w, cx| {
        p.automation_form
            .as_ref()
            .unwrap()
            .name
            .update(cx, |field, cx| field.set_text("Second audit v2", cx));
        p.discard_and_create_automation(w, cx);
    });
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    assert_eq!(
        host.requests()
            .into_iter()
            .filter(|r| r["op"] == "create_automation")
            .count(),
        5
    );
    assert_eq!(journal.automation_create(&local, &second_id).unwrap(), None);
    h.update(|p, w, cx| {
        let form = p.automation_form.as_ref().unwrap();
        assert!(form.unconfirmed_attempt.is_none());
        assert_ne!(form.request_id, second_id);
        assert!(
            form.submit_error
                .as_ref()
                .is_some_and(|(m, _)| m.contains("already created"))
        );
        p.close_automation_form(false, w, cx);
    });

    // 7. Discarding when the host confirms `not_found` proceeds cleanly with a fresh ID.
    let third_id = open_filled_form(
        &mut h,
        "Third audit",
        "Check links",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.update(|p, w, cx| p.submit_automation_form(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    h.update(|p, w, cx| {
        p.automation_form
            .as_ref()
            .unwrap()
            .name
            .update(cx, |field, cx| field.set_text("Third audit edited", cx));
        p.discard_and_create_automation(w, cx);
    });
    wait_until(&mut h, |p, _| p.automation_form.is_none());
    let creates: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|r| r["op"] == "create_automation")
        .collect();
    assert_eq!(creates.len(), 7);
    let fourth_id = creates[6]["request_id"].as_str().unwrap().to_owned();
    assert_ne!(fourth_id, third_id);
    assert_eq!(creates[6]["definition"]["name"], "Third audit edited");
    assert_eq!(journal.automation_create(&local, &third_id).unwrap(), None);
    assert_eq!(journal.automation_create(&local, &fourth_id).unwrap(), None);

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn automation_form_policy_refusal_prefill_guards_and_timezone_once_date() {
    if !isolated(
        "automations::automation_form_policy_refusal_prefill_guards_and_timezone_once_date",
    ) {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-autoform-guards-{}", std::process::id()));
    let repository = fixture_repository(&scratch);

    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("command_policy") => json!({
            "ok": false,
            "error": {"code": "internal", "message": "Policy store unavailable."}
        }),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    attach_test_journal(&mut h);
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });

    // Requirement 3: Never guess command policy; refuse to create when fetch fails.
    open_filled_form(&mut h, "Policy check", "Run audit", None);
    h.update(|p, w, cx| p.submit_automation_form(w, cx));
    wait_until(&mut h, |p, _| {
        p.automation_form.as_ref().is_some_and(|f| !f.submitting)
    });
    let requests = host.requests();
    assert!(requests.iter().any(|r| r["op"] == "command_policy"));
    assert!(!requests.iter().any(|r| r["op"] == "create_automation"));
    h.update(|p, _, _| {
        assert_eq!(
            p.automation_form
                .as_ref()
                .unwrap()
                .submit_error
                .as_ref()
                .map(|(m, u)| (m.as_str(), *u)),
            Some((POLICY_UNAVAILABLE_ERROR, false))
        );
    });

    // Where offers two placements: a project and a worktree of one are placed alike.
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-target-labels");
        for label in ["Its own worktree", "In place"] {
            assert!(
                frame.has_node(Role::Tab, |node| node.label.as_deref() == Some(label)),
                "{label}"
            );
        }
        assert!(!frame.has_node(Role::Tab, |node| {
            node.label.as_deref() == Some("An existing worktree")
        }));
    }

    // Requirement 5: Prefill sets mode/approval/thinking only once, never after user edits,
    // and only when the thread's harness matches form.harness.
    let claude_thread_id = "thr_0c44a9d1";
    let mut claude_snap = thread_snapshot(&repository, false);
    claude_snap.id = claude_thread_id.into();
    claude_snap.approval_mode = Some(ApprovalMode::Auto);
    claude_snap.thinking_level = Some(ThinkingLevel::High);
    claude_snap.harness = Some(ThreadHarness {
        id: HarnessId::Claude,
        version: None,
        mode: Some("bypass".into()),
        reported: None,
    });

    h.update(|p, w, cx| {
        p.close_automation_form(false, w, cx);
        if let Some(summary) = p
            .host
            .connection
            .threads_mut()
            .iter_mut()
            .find(|t| t.id == claude_thread_id)
        {
            summary.harness = Some(HarnessId::Claude);
        }
        p.open_automation_form_from_thread(claude_thread_id.into(), w, cx);
        // User edits mode and approval before prefill arrives; leaves thinking untouched.
        p.choose_automation_mode(HarnessId::Claude, "plan".into(), cx);
        p.choose_automation_approval(ApprovalMode::Ask, cx);
        p.apply_thread_prefill(&claude_snap, cx);
        let form = p.automation_form.as_ref().unwrap();
        assert_eq!(form.mode.as_deref(), Some("plan"));
        assert_eq!(form.approval, ApprovalMode::Ask);
        assert_eq!(form.thinking, Some(ThinkingLevel::High));

        // Second prefill call is ignored (prefill applies only once).
        let mut second = claude_snap.clone();
        second.thinking_level = Some(ThinkingLevel::Low);
        p.apply_thread_prefill(&second, cx);
        assert_eq!(
            p.automation_form.as_ref().unwrap().thinking,
            Some(ThinkingLevel::High)
        );
    });

    // Harness mismatch: switching form.harness prevents thread prefill from touching
    // mode/approval/thinking even when approval was not edited.
    let mut claude_ask_snap = claude_snap.clone();
    claude_ask_snap.approval_mode = Some(ApprovalMode::Ask);
    h.update(|p, w, cx| {
        p.close_automation_form(false, w, cx);
        p.open_automation_form_from_thread(claude_thread_id.into(), w, cx);
        p.choose_automation_harness(HarnessId::Codex, cx);
        let before_mode = p.automation_form.as_ref().unwrap().mode.clone();
        let before_thinking = p.automation_form.as_ref().unwrap().thinking;
        assert_eq!(
            p.automation_form.as_ref().unwrap().approval,
            ApprovalMode::Auto
        );
        p.apply_thread_prefill(&claude_ask_snap, cx);
        let form = p.automation_form.as_ref().unwrap();
        assert_eq!(form.harness, HarnessId::Codex);
        assert_eq!(form.mode, before_mode);
        assert_eq!(form.approval, ApprovalMode::Auto);
        assert_eq!(form.thinking, before_thinking);
    });

    // Requirement 6: Once date defaults to today's date in the chosen time zone, not UTC.
    let expected_kiritimati = today_date_in_time_zone("Pacific/Kiritimati").unwrap();
    let expected_honolulu = today_date_in_time_zone("Pacific/Honolulu").unwrap();
    assert_ne!(expected_kiritimati, expected_honolulu);

    h.update(|p, w, cx| {
        p.close_automation_form(false, w, cx);
        p.open_automation_form(w, cx);
        p.automation_form
            .as_ref()
            .unwrap()
            .time_zone
            .update(cx, |field, cx| field.set_text("Pacific/Kiritimati", cx));
    });
    wait_until(&mut h, |p, cx| {
        p.automation_form
            .as_ref()
            .is_some_and(|f| f.once_date.read(cx).text() == expected_kiritimati)
    });

    h.update(|p, _, cx| {
        p.automation_form
            .as_ref()
            .unwrap()
            .time_zone
            .update(cx, |field, cx| field.set_text("Pacific/Honolulu", cx));
    });
    wait_until(&mut h, |p, cx| {
        p.automation_form
            .as_ref()
            .is_some_and(|f| f.once_date.read(cx).text() == expected_honolulu)
    });

    // Once the user edits once_date manually, changing time_zone does not overwrite it.
    h.update(|p, _, cx| {
        let form = p.automation_form.as_ref().unwrap();
        form.once_date
            .update(cx, |field, cx| field.set_text("2028-04-10", cx));
        form.time_zone
            .update(cx, |field, cx| field.set_text("Pacific/Kiritimati", cx));
    });
    h.settle();
    h.update(|p, _, cx| {
        assert_eq!(
            p.automation_form
                .as_ref()
                .unwrap()
                .once_date
                .read(cx)
                .text(),
            "2028-04-10"
        );
    });

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn automation_form_reopen_offers_the_unconfirmed_attempt() {
    if !isolated("automations::automation_form_reopen_offers_the_unconfirmed_attempt") {
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("plait-autoform-reopen-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("create_automation") => json!({
            "ok": false,
            "error": {"code": "internal", "message": "Connection lost."}
        }),
        Some("list_automations") => json!({"ok": true, "result": {"automations": []}}),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });
    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    let journal = attach_test_journal(&mut h);
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });
    let req_id = open_filled_form(
        &mut h,
        "Daily audit",
        "Check Cargo.toml",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.window
        .update(&mut h.cx, |p, w, cx| p.submit_automation_form(w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| {
        p.automation_form
            .as_ref()
            .is_some_and(|f| f.unconfirmed_attempt.is_some())
    });
    // A stray close must not forget the attempt: reopening offers it again.
    h.draw();
    h.keystroke("escape");
    h.update(|p, _, _| assert!(p.automation_form.is_none()));
    assert!(
        journal
            .automation_create(&MachineId::default(), &req_id)
            .unwrap()
            .is_some()
    );
    h.window
        .update(&mut h.cx, |p, w, cx| p.open_automation_form(w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| {
        p.automation_form
            .as_ref()
            .is_some_and(|f| f.unconfirmed_attempt.is_some())
    });
    h.update(|p, _, _| {
        let form = p.automation_form.as_ref().unwrap();
        assert_eq!(form.request_id, req_id);
        assert_eq!(
            form.unconfirmed_attempt
                .as_ref()
                .map(|a| a.request_id.as_str()),
            Some(req_id.as_str())
        );
        assert!(
            form.submit_error
                .as_ref()
                .is_some_and(|(message, warning)| *warning
                    && message.contains("may not have been confirmed: Daily audit"))
        );
    });
    drop(host);
}

#[core::prelude::v1::test]
fn automation_form_reopened_never_matches_a_closed_forms_replies() {
    if !isolated("automations::automation_form_reopened_never_matches_a_closed_forms_replies") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoform-token-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });
    let open = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, w, cx| {
                p.open_automation_form(w, cx);
                p.automation_form_guard_values().unwrap()
            })
            .unwrap()
    };
    let first = open(&mut h);
    h.draw();
    h.keystroke("escape");
    let second = open(&mut h);
    // Every guard a late reply checks must differ, so the old form's replies are dropped.
    for (old, new) in first.iter().zip(second.iter()) {
        if *old != 0 || *new != 0 {
            assert_ne!(old, new);
        }
    }
    assert_ne!(first[0], second[0]);
}

fn editable_automation(folder: &Path) -> AutomationItem {
    let mut item = AutomationItem::from_summary(Summary {
        id: "auto-edit".into(),
        name: "Morning notes".into(),
        schedule: Schedule::Daily {
            time: "07:30".into(),
            time_zone: "Europe/Paris".into(),
        },
        target_path: folder.to_path_buf(),
        state: State::Active,
        next_run: Some(now_ms() + 3_600_000),
        last_result: None,
        pause_reason: None,
        error: None,
        thread_id: Some(THREAD.into()),
    });
    item.definition = Some(plait_client::host::automations::Definition {
        name: "Morning notes".into(),
        instructions: "Summarize yesterday's notes.".into(),
        target: plait_client::host::automations::Target::Directory {
            path: folder.to_path_buf(),
        },
        harness: HarnessId::Pi,
        provider: "faux".into(),
        model_id: "faux-1".into(),
        mode: None,
        thinking: None,
        approval: ApprovalMode::Auto,
        command_policy: plait_client::host::automations::CommandPolicy::Trusted,
        schedule: Schedule::Daily {
            time: "07:30".into(),
            time_zone: "Europe/Paris".into(),
        },
        catch_up_ms: Some(2 * 3_600_000),
    });
    item
}

#[core::prelude::v1::test]
fn automation_edit_opens_with_the_saved_definition_and_saves_it() {
    if !isolated("automations::automation_edit_opens_with_the_saved_definition_and_saves_it") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoedit-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let folder = scratch.join("notes");
    std::fs::create_dir_all(&folder).unwrap();
    let summary = json!({
        "id": "auto-edit",
        "name": "Evening notes",
        "schedule": {"kind": "daily", "time": "19:00", "timeZone": "Europe/Paris"},
        "target_path": folder,
        "state": "active",
        "next_run": now_ms() + 3_600_000,
        "last_result": null
    });
    let reply = summary.clone();
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("update_automation") => json!({"ok": true, "result": {"automation": reply}}),
        Some("list_automations") => json!({"ok": true, "result": {"automations": [reply]}}),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    h.update(|p, _, cx| {
        p.automations
            .set_for_test(true, vec![editable_automation(&folder)]);
        p.rebuild_projects(cx);
    });
    h.update(|p, w, cx| {
        p.open_automation_edit("auto-edit".into(), w, cx);
        let form = p.automation_form.as_ref().expect("edit form open");
        assert_eq!(form.editing.as_deref(), Some("auto-edit"));
        assert_eq!(form.name.read(cx).text(), "Morning notes");
        assert_eq!(form.target_kind, TargetKind::Directory);
        assert_eq!(form.schedule_kind, ScheduleKind::Daily);
        assert_eq!(form.time.read(cx).text(), "07:30");
        assert_eq!(form.time_zone.read(cx).text(), "Europe/Paris");
        assert_eq!(form.catch_up.read(cx).text(), "2h");
        // A saved window that is not the default is shown, not folded away.
        assert_eq!(form.missed, MissedRun::Custom);
        assert!(form.options_open);
        assert_eq!(form.directory.read(cx).text(), folder.to_str().unwrap());
    });
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().unwrap();
        form.name
            .update(cx, |field, cx| field.set_text("Evening notes", cx));
        form.time
            .update(cx, |field, cx| field.set_text("19:00", cx));
        form.command_policy = Some(HostCommandPolicy::Trusted);
    });
    h.window
        .update(&mut h.cx, |p, w, cx| p.submit_automation_form(w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| p.automation_form.is_none());

    let update = host
        .requests()
        .into_iter()
        .find(|r| r["op"] == "update_automation")
        .expect("update_automation sent");
    assert_eq!(update["id"], "auto-edit");
    let definition = &update["definition"];
    assert_eq!(definition["name"], "Evening notes");
    assert_eq!(definition["schedule"]["time"], "19:00");
    assert_eq!(
        definition["target"],
        json!({"kind": "directory", "path": folder})
    );
    assert_eq!(definition["harness"], "pi");
    assert_eq!(definition["catch_up_ms"], 2 * 3_600_000);
    assert!(
        !host
            .requests()
            .iter()
            .any(|r| r["op"] == "create_automation")
    );
    h.update(|p, _, _| {
        assert_eq!(
            p.automations.note.as_ref().map(|(id, message, error)| (
                id.as_str(),
                message.as_str(),
                *error
            )),
            Some(("auto-edit", "Saved.", false))
        );
        assert_eq!(p.automations.items[0].summary.name, "Evening notes");
    });

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn a_failed_set_up_is_deleted_once_its_retry_is_created() {
    if !isolated("automations::a_failed_set_up_is_deleted_once_its_retry_is_created") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoretry-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("create_automation") => json!({
            "ok": true,
            "result": {
                "automation": {
                    "id": "auto_new",
                    "state": "preparing",
                    "admission_request_id": "automation-auto_new",
                    "cursor": 1735722000000u64,
                    "error": null
                }
            }
        }),
        Some("delete_automation") => json!({"ok": true, "result": {"deleted": true}}),
        _ => json!({"ok": false, "error": {"code": "invalid_request", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    attach_test_journal(&mut h);
    h.update(|p, _, cx| {
        let mut failed = editable_automation(&repository);
        failed.definition.as_mut().unwrap().target =
            plait_client::host::automations::Target::Project {
                checkout: repository.clone(),
            };
        failed.summary.id = "auto-failed".into();
        failed.summary.state = State::Failed;
        failed.summary.thread_id = None;
        failed.thread_id = None;
        failed.error = Some("The folder could not be read.".into());
        p.automations.set_for_test(true, vec![failed]);
        p.rebuild_projects(cx);
    });
    h.update(|p, w, cx| {
        p.open_automation_retry("auto-failed".into(), w, cx);
        let form = p.automation_form.as_mut().expect("retry form open");
        // A new automation: nothing is fixed, and it names what it replaces.
        assert_eq!(form.editing, None);
        assert_eq!(form.replaces.as_deref(), Some("auto-failed"));
        assert_eq!(form.target_kind, TargetKind::Project);
        assert_eq!(form.project_checkout, repository);
        assert_eq!(form.time.read(cx).text(), "07:30");
        form.command_policy = Some(HostCommandPolicy::Sandboxed);
    });
    h.window
        .update(&mut h.cx, |p, w, cx| p.submit_automation_form(w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| {
        p.automation_form.is_none() && p.automations.by_id("auto-failed").is_none()
    });

    let requests = host.requests();
    let position = |op: &str| requests.iter().position(|r| r["op"] == op);
    let created = position("create_automation").expect("create_automation sent");
    let deleted = position("delete_automation").expect("delete_automation sent");
    assert!(
        created < deleted,
        "the failed set-up outlives a refused retry"
    );
    assert_eq!(requests[deleted]["id"], "auto-failed");
    assert_eq!(requests[created]["definition"]["name"], "Morning notes");

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn the_schedule_is_chosen_from_lists_or_typed() {
    use crate::ui::automation_form::ScheduleField;
    if !isolated("automations::the_schedule_is_chosen_from_lists_or_typed") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autopick-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::with_host(&repository, None, 1380., 860., None);
    h.connect(&repository, false);
    h.update(|p, w, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.open_automation_form(w, cx);
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-chips");
        for label in ["At: 09:00", "Time zone: UTC"] {
            assert!(
                frame.has_node(Role::Button, |node| node.label.as_deref() == Some(label)),
                "{label}"
            );
        }
        // Nothing asks for a time, date or zone to be typed in a format.
        assert!(!frame.nodes.iter().any(|node| {
            node.value
                .as_deref()
                .is_some_and(|text| text.contains("HH:mm") || text.contains("IANA"))
        }));
    }
    let pick = |h: &mut Harness, field: ScheduleField| {
        h.update(move |p, w, cx| p.open_automation_schedule_picker(field, w, cx));
        h.settle();
    };
    let text = |h: &mut Harness, field: ScheduleField| {
        let mut text = String::new();
        h.update(|p, _, cx| {
            let form = p.automation_form.as_ref().expect("form open");
            let holder = match field {
                ScheduleField::Time => &form.time,
                ScheduleField::Minute => &form.hourly_minute,
                ScheduleField::Date => &form.once_date,
                ScheduleField::Zone => &form.time_zone,
            };
            text = holder.read(cx).text().to_owned();
        });
        text
    };

    // Time: every half hour, a search, and a time between them typed in.
    pick(&mut h, ScheduleField::Time);
    let times = shown(&mut h);
    assert_eq!(times.len(), 48);
    assert_eq!((times[0].as_str(), times[47].as_str()), ("00:00", "23:30"));
    set_query(&mut h, "17:3");
    assert_eq!(shown(&mut h), ["17:30"]);
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Time), "17:30");
    h.update(|p, _, _| assert!(p.overlay.is_none() && p.automation_form.is_some()));
    pick(&mut h, ScheduleField::Time);
    set_query(&mut h, "7:45");
    assert_eq!(shown(&mut h)[0], "Use 07:45");
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Time), "07:45");
    // A time between the half hours is listed once it is the one chosen.
    pick(&mut h, ScheduleField::Time);
    assert!(shown(&mut h).contains(&"07:45".to_owned()));
    set_query(&mut h, "lunch");
    assert!(shown(&mut h).is_empty());
    press(&mut h, "escape");
    assert_eq!(text(&mut h, ScheduleField::Time), "07:45");

    // The list opens on the chosen time, so Enter keeps it.
    pick(&mut h, ScheduleField::Time);
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Time), "07:45");

    // Minute, for an hourly schedule.
    h.update(|p, _, cx| {
        p.automation_form.as_mut().unwrap().schedule_kind = ScheduleKind::Hourly;
        cx.notify();
    });
    pick(&mut h, ScheduleField::Minute);
    assert_eq!(shown(&mut h).len(), 12);
    set_query(&mut h, "7");
    assert_eq!(shown(&mut h)[0], "Use :07");
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Minute), "07");
    pick(&mut h, ScheduleField::Minute);
    set_query(&mut h, "60");
    assert!(shown(&mut h).is_empty());
    press(&mut h, "escape");

    // Date, for a one-time schedule: the days ahead, and a later one typed.
    h.update(|p, _, cx| {
        let form = p.automation_form.as_mut().unwrap();
        form.schedule_kind = ScheduleKind::Once;
        form.once_date
            .update(cx, |field, cx| field.set_text("2026-06-01", cx));
        cx.notify();
    });
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.has_node(Role::Button, |node| {
            node.label
                .as_deref()
                .is_some_and(|label| label.starts_with("On: Mon, Jun 1"))
        }));
    }
    pick(&mut h, ScheduleField::Date);
    let days = shown(&mut h);
    // The chosen day is listed even when it is not among the days ahead.
    assert!(days.len() >= 90, "{}", days.len());
    set_query(&mut h, "2031-03-01");
    assert_eq!(shown(&mut h), ["Use Sat, Mar 1, 2031"]);
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Date), "2031-03-01");
    pick(&mut h, ScheduleField::Date);
    set_query(&mut h, "2031-02-30");
    assert!(shown(&mut h).is_empty());
    press(&mut h, "escape");

    // Time zone: this device's zones by name, and one typed whole.
    pick(&mut h, ScheduleField::Zone);
    assert_eq!(shown(&mut h)[0], "UTC");
    set_query(&mut h, "Mars/Olympus_Mons");
    assert_eq!(shown(&mut h), ["Use Mars/Olympus_Mons"]);
    // Part of a name is a search, never a zone to use.
    set_query(&mut h, "Olympus");
    assert!(shown(&mut h).is_empty());
    set_query(&mut h, "Europe/Paris");
    press(&mut h, "enter");
    assert_eq!(text(&mut h, ScheduleField::Zone), "Europe/Paris");
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Time zone: Europe/Paris")
        }));
    }

    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn create_and_run_once_asks_for_one_run_when_set_up_is_done() {
    if !isolated("automations::create_and_run_once_asks_for_one_run_when_set_up_is_done") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autofirst-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let set_up = Arc::new(AtomicBool::new(false));
    let ready = set_up.clone();
    let target = repository.clone();
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("create_automation") => json!({
            "ok": true,
            "result": {
                "automation": {
                    "id": "auto_new",
                    "state": "preparing",
                    "admission_request_id": "automation-auto_new",
                    "cursor": 1735722000000u64,
                    "error": null
                }
            }
        }),
        Some("list_automations") => json!({"ok": true, "result": {"automations": [{
            "id": "auto_new",
            "name": "Docs check",
            "schedule": {"kind": "weekdays", "time": "09:00", "timeZone": "UTC"},
            "target_path": target,
            "state": if ready.load(Ordering::Relaxed) { "active" } else { "preparing" },
            "next_run": null,
            "last_result": null
        }]}}),
        Some("run_automation_now") => json!({"ok": true, "result": {"occurrence": {
            "request_id": "manual-first",
            "due": 1735722000000u64,
            "outcome": "queued",
            "detail": null
        }}}),
        _ => json!({"ok": false, "error": {"code": "internal", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    attach_test_journal(&mut h);
    h.update(|p, _, _| p.automations.set_for_test(true, Vec::new()));
    open_filled_form(
        &mut h,
        "Docs check",
        "Check the docs for broken links.",
        Some(HostCommandPolicy::Sandboxed),
    );
    h.draw();
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        frame.assert_no_duplicates("automation-form-first-run");
        assert!(frame.has_node(Role::Button, |node| {
            node.label.as_deref() == Some("Create and run once now")
        }));
    }
    h.window
        .update(&mut h.cx, |p, w, cx| p.create_automation(true, w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| {
        p.automation_form.is_none() && p.automations.by_id("auto_new").is_some()
    });
    let runs = |host: &ScriptedAutomationHost| {
        host.requests()
            .iter()
            .filter(|r| r["op"] == "run_automation_now")
            .count()
    };
    // Nothing is asked for while it is still being set up.
    h.update(|p, w, cx| {
        assert_eq!(p.automations.first_run.as_deref(), Some("auto_new"));
        let epoch = p.host.connection.epoch;
        p.watch_first_run("auto_new".into(), epoch, 0, w, cx);
        assert_eq!(p.automations.first_run.as_deref(), Some("auto_new"));
    });
    h.settle();
    assert_eq!(runs(&host), 0);

    set_up.store(true, Ordering::Relaxed);
    h.update(|p, _, cx| p.refresh_automations(cx));
    wait_until(&mut h, |p, _| {
        p.automations
            .by_id("auto_new")
            .is_some_and(|item| item.summary.state == State::Active)
    });
    h.update(|p, w, cx| {
        let epoch = p.host.connection.epoch;
        p.watch_first_run("auto_new".into(), epoch, 0, w, cx);
        // Asked for once: the wish is spent, so a later look asks for nothing.
        assert_eq!(p.automations.first_run, None);
        p.watch_first_run("auto_new".into(), epoch, 0, w, cx);
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    while runs(&host) == 0 {
        h.settle();
        assert!(Instant::now() < deadline, "the first run was not asked for");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.settle();
    let requests = host.requests();
    let run: Vec<_> = requests
        .iter()
        .filter(|r| r["op"] == "run_automation_now")
        .collect();
    assert_eq!(run.len(), 1);
    assert_eq!(run[0]["id"], "auto_new");

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn a_plain_create_asks_for_no_first_run() {
    if !isolated("automations::a_plain_create_asks_for_no_first_run") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autoplain-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let host = ScriptedAutomationHost::start(move |request| match request["op"].as_str() {
        Some("create_automation") => json!({
            "ok": true,
            "result": {
                "automation": {
                    "id": "auto_new",
                    "state": "active",
                    "admission_request_id": "automation-auto_new",
                    "cursor": 1735722000000u64,
                    "error": null
                }
            }
        }),
        _ => json!({"ok": false, "error": {"code": "internal", "message": "unused"}}),
    });

    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    attach_test_journal(&mut h);
    h.update(|p, _, _| p.automations.set_for_test(true, Vec::new()));
    open_filled_form(
        &mut h,
        "Docs check",
        "Check the docs for broken links.",
        Some(HostCommandPolicy::Sandboxed),
    );
    // Pressing the other button first, then Create, leaves no wish behind.
    h.update(|p, _, _| p.automation_form.as_mut().unwrap().run_after_create = true);
    h.window
        .update(&mut h.cx, |p, w, cx| p.create_automation(false, w, cx))
        .unwrap();
    wait_until(&mut h, |p, _| {
        p.automation_form.is_none() && p.automations.by_id("auto_new").is_some()
    });
    h.settle();
    h.update(|p, _, _| assert_eq!(p.automations.first_run, None));
    assert!(
        !host
            .requests()
            .iter()
            .any(|r| r["op"] == "run_automation_now")
    );

    drop(h);
    drop(host);
    std::fs::remove_dir_all(scratch).unwrap();
}

#[core::prelude::v1::test]
fn a_pi_draft_opens_the_form_with_its_schedule_and_the_threads_agent() {
    if !isolated("automations::a_pi_draft_opens_the_form_with_its_schedule_and_the_threads_agent") {
        return;
    }
    let scratch = std::env::temp_dir().join(format!("plait-autodraft-{}", std::process::id()));
    let repository = fixture_repository(&scratch);
    let mut h = Harness::new(&repository, None, 1380., 860.);
    h.connect(&repository, false);
    h.update(|p, _, cx| {
        p.automations.set_for_test(true, Vec::new());
        p.rebuild_projects(cx);
    });
    h.change_snapshot(add_draft_call);
    h.update(|p, _, _| {
        let view = p
            .workspace
            .formatted
            .tools
            .get("draft-1")
            .expect("draft view");
        assert_eq!(
            view.draft.as_ref().map(|d| d.name.as_str()),
            Some("Weekday standup notes")
        );
    });
    #[cfg(debug_assertions)]
    {
        let frame = h.draw_a11y();
        let button = frame
            .nodes
            .iter()
            .find(|node| {
                node.role == Role::Button && node.label.as_deref() == Some("Review and create…")
            })
            .expect("draft button");
        let center = button.bounds.center();
        super::settings_modal::click(&mut h, f32::from(center.x), f32::from(center.y));
    }
    #[cfg(not(debug_assertions))]
    h.update(|p, w, cx| {
        let draft = plait_client::automation_form::parse_draft(DRAFT_ARGUMENTS).unwrap();
        p.open_automation_form_from_draft(THREAD.into(), draft, w, cx);
    });
    h.update(|p, _, cx| {
        let form = p
            .automation_form
            .as_ref()
            .expect("form open from the draft");
        assert!(form.editing.is_none());
        assert_eq!(form.caller_thread_id.as_deref(), Some(THREAD));
        assert_eq!(form.name.read(cx).text(), "Weekday standup notes");
        assert!(
            form.instructions
                .read(cx)
                .saved_draft()
                .0
                .starts_with("Read yesterday's commits")
        );
        assert_eq!(form.schedule_kind, ScheduleKind::Weekdays);
        assert_eq!(form.time.read(cx).text(), "08:45");
        assert_eq!(form.time_zone.read(cx).text(), "America/New_York");
        assert_eq!(form.catch_up.read(cx).text(), "1h");
        assert_eq!(form.target_kind, TargetKind::Project);
    });
    drop(h);
    std::fs::remove_dir_all(scratch).unwrap();
}
