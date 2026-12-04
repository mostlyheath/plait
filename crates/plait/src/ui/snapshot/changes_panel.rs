//! What the Changes panel and commit box draw, and when: the staging switch,
//! Stage all and Unstage all, the first-open hint, and the result note.
use super::*;
use plait_client::{
    model::{Change, Snapshot},
    state::{Job, Reply},
};

/// Show these files as the repository's status, with one selected.
fn status(h: &mut Harness, repo: &Path, changes: &[(&str, u8, u8)], pick: (usize, DiffMode)) {
    let changes: Vec<Change> = changes
        .iter()
        .map(|&(path, index, worktree)| Change {
            path: path.into(),
            original: None,
            index,
            worktree,
        })
        .collect();
    let root = repo.to_owned();
    h.update(move |p, _, cx| {
        let epoch = p.state.repository.epoch();
        let snapshot = Snapshot {
            root: root.clone(),
            branch: "main".into(),
            named: true,
            tracking: None,
            changes,
            elapsed: Duration::ZERO,
            plain: false,
        };
        p.state.repository.complete(
            Job::Status { epoch, path: root },
            Reply::Status(Ok(Arc::new(snapshot))),
        );
        p.state.repository.select(pick.0, pick.1);
        p.pump(cx);
    });
}

fn open_changes(h: &mut Harness, repo: &Path) {
    h.connect(repo, false);
    h.draw();
    h.update(|p, w, cx| p.show_tab(crate::ui::Workspace::Changes, w, cx));
}

#[cfg(debug_assertions)]
mod drawn {
    use super::*;

    /// The bounds of the node whose id is exactly `id`, not merely a name
    /// that ends the same way.
    fn bounds(frame: &crate::ui::a11y::A11yFrame, id: &str) -> Option<Bounds<Pixels>> {
        frame
            .nodes
            .iter()
            .find(|n| {
                n.path.ends_with(id)
                    && !n.path[..n.path.len() - id.len()]
                        .chars()
                        .last()
                        .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
            })
            .map(|n| n.bounds)
    }

    /// The first diff line drawn, whatever its number.
    fn first_line(frame: &crate::ui::a11y::A11yFrame) -> Bounds<Pixels> {
        frame
            .nodes
            .iter()
            .find(|n| n.path.contains("diff-line"))
            .expect("a diff line")
            .bounds
    }

    fn has(frame: &crate::ui::a11y::A11yFrame, id: &str) -> bool {
        bounds(frame, id).is_some()
    }

    #[core::prelude::v1::test]
    fn the_staging_switch_and_stage_all_show_only_what_applies() {
        if !isolated(
            "changes_panel::drawn::the_staging_switch_and_stage_all_show_only_what_applies",
        ) {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-switch"));
        let mut h = Harness::new(&repo, None, 1380., 860.);
        open_changes(&mut h, &repo);

        // Only unstaged changes: no switch, one Stage all.
        status(
            &mut h,
            &repo,
            &[("notes.md", b'?', b'?')],
            (0, DiffMode::Unstaged),
        );
        let frame = h.draw_a11y();
        assert!(!has(&frame, "unstaged") && !has(&frame, "staged"), "switch");
        assert!(has(&frame, "diff-stage"));
        assert!(has(&frame, "stage-all") && !has(&frame, "unstage-all"));

        // Only staged changes: no switch, one Unstage all.
        status(
            &mut h,
            &repo,
            &[("src/review.rs", b'M', b' ')],
            (0, DiffMode::Staged),
        );
        let frame = h.draw_a11y();
        assert!(!has(&frame, "unstaged") && !has(&frame, "staged"), "switch");
        assert!(!has(&frame, "stage-all") && has(&frame, "unstage-all"));

        // Both sides of one file: the switch, and both buttons.
        status(
            &mut h,
            &repo,
            &[("src/review.rs", b'M', b'M')],
            (0, DiffMode::Unstaged),
        );
        let frame = h.draw_a11y();
        assert!(has(&frame, "unstaged") && has(&frame, "staged"), "switch");
        assert!(has(&frame, "stage-all") && has(&frame, "unstage-all"));
    }

    #[core::prelude::v1::test]
    fn a_file_gaining_its_other_side_does_not_move_the_diff() {
        if !isolated("changes_panel::drawn::a_file_gaining_its_other_side_does_not_move_the_diff") {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-gain"));
        let mut h = Harness::new(&repo, None, 900., 600.);
        open_changes(&mut h, &repo);
        status(
            &mut h,
            &repo,
            &[("src/review.rs", b'M', b' ')],
            (0, DiffMode::Staged),
        );
        let before = h.draw_a11y();
        assert!(!has(&before, "unstaged"));
        let stage = bounds(&before, "diff-stage").expect("stage");
        let line = first_line(&before);
        // An agent's edit, or a stage, gives the file an unstaged side too.
        status(
            &mut h,
            &repo,
            &[("src/review.rs", b'M', b'M')],
            (0, DiffMode::Staged),
        );
        let after = h.draw_a11y();
        assert!(has(&after, "unstaged") && has(&after, "staged"), "switch");
        assert_eq!(bounds(&after, "diff-stage").unwrap(), stage);
        assert_eq!(first_line(&after), line);
    }

    #[core::prelude::v1::test]
    fn unstage_all_stays_put_when_stage_all_goes() {
        if !isolated("changes_panel::drawn::unstage_all_stays_put_when_stage_all_goes") {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-place"));
        let mut h = Harness::new(&repo, None, 1380., 860.);
        open_changes(&mut h, &repo);
        status(
            &mut h,
            &repo,
            &[("notes.md", b'?', b'?'), ("src/review.rs", b'M', b' ')],
            (0, DiffMode::Unstaged),
        );
        let both = h.draw_a11y();
        let unstage = bounds(&both, "unstage-all").expect("unstage all");
        // Stage all was clicked: everything is staged and it has gone.
        status(
            &mut h,
            &repo,
            &[("notes.md", b'A', b' '), ("src/review.rs", b'M', b' ')],
            (0, DiffMode::Staged),
        );
        let after = h.draw_a11y();
        assert!(!has(&after, "stage-all"));
        assert_eq!(bounds(&after, "unstage-all").unwrap(), unstage);
    }

    #[core::prelude::v1::test]
    fn a_note_that_has_left_keeps_the_commit_button_where_it_was() {
        if !isolated(
            "changes_panel::drawn::a_note_that_has_left_keeps_the_commit_button_where_it_was",
        ) {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-row"));
        let mut h = Harness::new(&repo, None, 1380., 860.);
        open_changes(&mut h, &repo);
        h.update(|p, _, _| {
            // Long enough to wrap in a narrow commit box.
            let note = "Committed 1a2b3c4: ".to_owned() + &"a long subject ".repeat(12);
            p.state.repository.write_mut().note = Some((note, false));
        });
        let shown = bounds(&h.draw_a11y(), "commit").expect("commit");
        h.update(|p, _, _| p.state.repository.write_mut().note_expired = true);
        assert_eq!(bounds(&h.draw_a11y(), "commit").unwrap(), shown);
    }

    #[core::prelude::v1::test]
    fn the_line_number_hint_is_offered_once_unless_counts_and_hints_is_on() {
        if !isolated(
            "changes_panel::drawn::the_line_number_hint_is_offered_once_unless_counts_and_hints_is_on",
        ) {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-hint"));
        let mut h = Harness::new(&repo, None, 1380., 860.);
        open_changes(&mut h, &repo);
        assert!(has(&h.draw_a11y(), "changes-hint"), "first open");
        h.update(|p, w, cx| p.show_tab(crate::ui::Workspace::Conversation, w, cx));
        h.draw();
        h.update(|p, w, cx| p.show_tab(crate::ui::Workspace::Changes, w, cx));
        assert!(!has(&h.draw_a11y(), "changes-hint"), "second open");
        // Leaving by any route ends the visit, not only a tab key.
        h.update(|p, _, _| p.tabs.model.panel_mut().unwrap().close());
        h.draw();
        h.update(|p, _, _| {
            p.tabs
                .model
                .panel_mut()
                .unwrap()
                .open_on(plait_client::panel::PanelKind::Changes)
        });
        assert!(!has(&h.draw_a11y(), "changes-hint"), "reopened another way");
        h.update(|p, _, _| p.preferences.value.show_counts_and_hints = Some(true));
        assert!(has(&h.draw_a11y(), "changes-hint"), "Counts and Hints on");
        h.update(|p, _, _| p.preferences.value.show_counts_and_hints = Some(false));
        assert!(!has(&h.draw_a11y(), "changes-hint"), "Counts and Hints off");
    }

    #[core::prelude::v1::test]
    fn the_panel_does_not_repeat_what_the_header_and_tab_say() {
        if !isolated("changes_panel::drawn::the_panel_does_not_repeat_what_the_header_and_tab_say")
        {
            return;
        }
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let repo = fixture_repository(&home.join("changes-panel-once"));
        let mut h = Harness::new(&repo, None, 1380., 860.);
        open_changes(&mut h, &repo);
        h.update(|p, _, _| p.workspace.panel_change_total = Some("+3 −1".into()));
        let frame = h.draw_a11y();
        assert!(has(&frame, "header-panel-totals"));
        assert!(!has(&frame, "panel-working-totals"));
        assert!(!has(&frame, "panel-editor"));
        // With no thread the header has no toggle, so the panel says them.
        h.update(|p, _, _| p.host.thread.selected = None);
        let frame = h.draw_a11y();
        assert!(!has(&frame, "header-panel-totals"));
        assert!(has(&frame, "panel-working-totals"));
    }
}

#[core::prelude::v1::test]
fn open_in_editor_from_the_changes_panel_opens_the_selected_file() {
    if !isolated("changes_panel::open_in_editor_from_the_changes_panel_opens_the_selected_file") {
        return;
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let repo = fixture_repository(&home.join("changes-panel-editor"));
    let mut h = Harness::new(&repo, None, 1380., 860.);
    open_changes(&mut h, &repo);
    status(
        &mut h,
        &repo,
        &[("src/review.rs", b'M', b'M')],
        (0, DiffMode::Unstaged),
    );
    h.update(|p, _, _| {
        p.preferences.value.open_files_with =
            plait_client::handoff::EditorChoice::Custom("ed {file} {line} {project}".into());
    });
    h.draw();
    h.keystroke("cmd-alt-e");
    let started = h
        .window
        .update(&mut h.cx, |p, _, _| std::mem::take(&mut p.ways_out.started))
        .unwrap();
    assert_eq!(started.len(), 1, "{started:?}");
    assert!(started[0].args[0].ends_with("src/review.rs"), "{started:?}");
    // The palette lists it, and it is not refused while the panel is open.
    let item = crate::ui::actions::ACTIONS
        .iter()
        .find(|a| a.id == "file.open_in_editor")
        .expect("the action stays in the table");
    assert_eq!(item.title, "Open in Editor");
}

#[core::prelude::v1::test]
fn a_plain_result_note_leaves_after_five_seconds_and_keeps_its_row() {
    if !isolated("changes_panel::a_plain_result_note_leaves_after_five_seconds_and_keeps_its_row") {
        return;
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let repo = fixture_repository(&home.join("changes-panel-note"));
    let mut h = Harness::new(&repo, None, 1380., 860.);
    open_changes(&mut h, &repo);
    let note = |h: &mut Harness, text: &'static str, failed: bool, undo: bool| {
        h.update(move |p, _, cx| {
            let owner = p.state.checkout_id();
            let write = p.state.repository.write_mut();
            write.note = Some((text.into(), failed));
            write.note_expired = false;
            write.note_seq += 1;
            write.undo = undo.then(|| plait_client::git::Backup {
                path: "src/review.rs".into(),
                blob: "0".repeat(40),
                executable: false,
                after: None,
            });
            p.expire_note_later(owner, cx);
        });
    };
    let expired = |h: &mut Harness| {
        h.window
            .update(&mut h.cx, |p, _, _| p.state.repository.write().note_expired)
            .unwrap()
    };

    note(&mut h, "Staged 1 file", false, false);
    h.cx.advance_clock(Duration::from_secs(3));
    h.cx.run_until_parked();
    assert!(!expired(&mut h), "still on screen at three seconds");
    // A newer result restarts the five seconds.
    note(&mut h, "Unstaged 1 file", false, false);
    h.cx.advance_clock(Duration::from_secs(3));
    h.cx.run_until_parked();
    assert!(
        !expired(&mut h),
        "the first timer must not retire the second note"
    );
    h.cx.advance_clock(Duration::from_secs(2));
    h.cx.run_until_parked();
    assert!(expired(&mut h), "gone five seconds after the last result");

    // A failure and a discard's Undo are never removed by the timer.
    note(&mut h, "Cannot stage: locked", true, false);
    h.cx.advance_clock(Duration::from_secs(30));
    h.cx.run_until_parked();
    assert!(!expired(&mut h), "a failure stays");
    note(&mut h, "Discarded changes to review.rs", false, true);
    h.cx.advance_clock(Duration::from_secs(30));
    h.cx.run_until_parked();
    assert!(!expired(&mut h), "Undo stays until the next action");
}

/// A scene the walk draws at both sizes: one side, both sides, a note.
pub(super) fn walk(
    repository: &Path,
    output: Option<&Path>,
    suffix: &str,
    width: f32,
    height: f32,
) {
    let mut h = Harness::new(repository, output, width, height);
    open_changes(&mut h, repository);
    status(
        &mut h,
        repository,
        &[("notes.md", b'?', b'?')],
        (0, DiffMode::Unstaged),
    );
    h.capture(&format!("changes-only-unstaged-{suffix}"));
    status(
        &mut h,
        repository,
        &[("src/review.rs", b'M', b'M'), ("notes.md", b'?', b'?')],
        (0, DiffMode::Unstaged),
    );
    h.capture(&format!("changes-both-sides-{suffix}"));
    status(
        &mut h,
        repository,
        &[("src/review.rs", b'M', b' '), ("notes.md", b'A', b' ')],
        (0, DiffMode::Staged),
    );
    h.update(|p, _, _| {
        p.state.repository.write_mut().note = Some(("Staged 1 file".into(), false));
    });
    h.capture(&format!("changes-only-staged-note-{suffix}"));
    h.update(|p, _, _| {
        let write = p.state.repository.write_mut();
        write.note_expired = true;
    });
    h.capture(&format!("changes-note-gone-{suffix}"));
}

/// Only these scenes, for looking at the panel quickly.
#[core::prelude::v1::test]
fn changes_panel_snapshots() {
    if !isolated("changes_panel::changes_panel_snapshots") {
        return;
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let repo = fixture_repository(&home.join("changes-panel-scenes"));
    let output = std::env::var_os("PLAIT_SNAPSHOT_DIR").map(PathBuf::from);
    for (suffix, width, height) in [("wide", 1380., 860.), ("narrow", 900., 600.)] {
        walk(&repo, output.as_deref(), suffix, width, height);
    }
}
