//! Staging and committing from Changes.
//!
//! plait-client runs each write on the background executor and refreshes status
//! afterwards; this file asks for writes and shows how they went. A write is
//! refused while another is queued or running, so a double click is one write.

use super::{Plait, theme::*};
use gpui::{prelude::*, *};
use plait_client::{
    git::WriteOp,
    git_step::{Sync, sync},
    model::{Change, Snapshot},
};
use std::path::PathBuf;

/// How long a result such as `Staged 1 file` stays under the commit box.
const NOTE_SECONDS: u64 = 5;

pub(super) struct CommitAttempt {
    pub(super) thread: Option<plait_client::ownership::ThreadKey>,
    pub(super) revision: u64,
    pub(super) message: String,
}

fn sync_of(snapshot: &Snapshot) -> Sync {
    sync(snapshot.named, snapshot.tracking.as_ref())
}

/// A change's paths for staging. A rename also names where it came from, so
/// both sides of it move together.
pub(super) fn change_paths(change: &Change) -> Vec<PathBuf> {
    let mut paths = vec![change.path.clone()];
    paths.extend(change.original.clone());
    paths
}

fn commit_blocker(
    busy: bool,
    conflicts: usize,
    staged: usize,
    message: &str,
) -> Option<&'static str> {
    if busy {
        Some("Git is still working.")
    } else if conflicts > 0 {
        Some("Resolve the conflicts, then mark each file resolved.")
    } else if staged == 0 {
        Some("Stage a change to commit it.")
    } else if message.trim().is_empty() {
        Some("Write a commit message.")
    } else {
        None
    }
}

fn shortcut_submits(focused: bool, blocker: Option<&str>) -> bool {
    focused && blocker.is_none()
}

impl Plait {
    /// Ask for a write and start it if nothing else is running.
    pub(super) fn git_write(&mut self, op: WriteOp, cx: &mut Context<Self>) {
        if !self.checkout_matches_thread() {
            self.notice = Some("Checkout identity is not verified.".into());
            cx.notify();
            return;
        }
        self.git_write_for(self.state.checkout_id(), op, cx);
    }

    pub(super) fn git_write_for(
        &mut self,
        owner: plait_client::state::CheckoutId,
        op: WriteOp,
        cx: &mut Context<Self>,
    ) {
        if self.state.request_write_for(owner, op) {
            self.pump(cx);
        }
        cx.notify();
    }

    /// Stage or unstage one changed file.
    pub(super) fn stage_change(&mut self, index: usize, stage: bool, cx: &mut Context<Self>) {
        let Some(change) = self
            .state
            .repository
            .snapshot()
            .ready()
            .and_then(|snapshot| snapshot.changes.get(index))
        else {
            return;
        };
        let paths = change_paths(change);
        self.git_write(
            if stage {
                WriteOp::Stage(paths)
            } else {
                WriteOp::Unstage(paths)
            },
            cx,
        );
    }

    /// Counted once per status read, not on every frame.
    fn staged_count(&self) -> usize {
        self.state.repository.staged()
    }

    fn commit_message_text(&self, cx: &App) -> String {
        self.workspace
            .commit_message
            .read(cx)
            .text()
            .trim_end()
            .to_owned()
    }

    /// Why Commit is unavailable, in words, or `None` when it can run.
    fn commit_blocker(&self, cx: &App) -> Option<&'static str> {
        commit_blocker(
            self.state.repository.write().busy(),
            self.state.repository.conflicts(),
            self.staged_count(),
            self.workspace.commit_message.read(cx).text(),
        )
    }

    pub(super) fn commit_staged(&mut self, cx: &mut Context<Self>) {
        if self.commit_blocker(cx).is_some() {
            return;
        }
        let message = self.commit_message_text(cx);
        self.commit_sends.insert(
            self.state.checkout_id(),
            CommitAttempt {
                thread: self.host.read_stamp().thread,
                revision: self.workspace.commit_message.read(cx).revision(),
                message: message.clone(),
            },
        );
        self.git_write(WriteOp::Commit { message }, cx);
    }

    /// Clear the message once its commit lands, never on a failure, and not
    /// if it was edited while the commit ran.
    pub(super) fn after_git_write(
        &mut self,
        owner: plait_client::state::CheckoutId,
        cx: &mut Context<Self>,
    ) {
        if owner == self.state.checkout_id() {
            self.refresh_cleanup(cx);
        }
        self.expire_note_later(owner, cx);
        let committed = self
            .state
            .write_for(owner)
            .and_then(|write| write.committed.take())
            .is_some();
        let Some(sent) = self.commit_sends.remove(&owner) else {
            return;
        };
        if committed
            && owner == self.state.checkout_id()
            && sent.thread == self.host.read_stamp().thread
            && sent.revision == self.workspace.commit_message.read(cx).revision()
            && sent.message == self.commit_message_text(cx)
        {
            self.workspace
                .commit_message
                .update(cx, |field, cx| field.set_text("", cx));
        }
    }

    /// A plain success note leaves five seconds after it arrived. The wait is
    /// a background timer; when it ends, a newer result or a failure is left.
    pub(super) fn expire_note_later(
        &mut self,
        owner: plait_client::state::CheckoutId,
        cx: &mut Context<Self>,
    ) {
        let Some(write) = self.state.write_for(owner) else {
            return;
        };
        if !write.note_is_transient() {
            return;
        }
        let seq = write.note_seq;
        let wait = cx
            .background_executor()
            .timer(std::time::Duration::from_secs(NOTE_SECONDS));
        cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .state
                    .write_for(owner)
                    .is_some_and(|write| write.expire_note(seq))
                {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Ask in a native alert, then discard. Undo stays offered afterwards.
    pub(super) fn confirm_discard(
        &mut self,
        op: WriteOp,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = self.state.checkout_id();
        let machine = self.machines.active.clone();
        let answer = window.prompt(
            PromptLevel::Warning,
            &title,
            Some("Plait keeps a copy, so you can undo this until your next Git action."),
            &[
                PromptButton::Other("Discard".into()),
                PromptButton::Cancel("Cancel".into()),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    if this.machines.active == machine {
                        this.git_write_for(owner, op, cx);
                    }
                });
            }
        })
        .detach();
    }

    /// Discard the selected file's unstaged changes, or delete it if untracked.
    pub(super) fn discard_file(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(change) = self
            .state
            .repository
            .snapshot()
            .ready()
            .and_then(|snapshot| snapshot.changes.get(index))
        else {
            return;
        };
        let untracked = change.index == b'?';
        let title = if untracked {
            format!("Delete {}?", change.display_path())
        } else {
            format!("Discard unstaged changes to {}?", change.display_path())
        };
        let op = WriteOp::Discard {
            guard: None,
            path: change.path.clone(),
            untracked,
            hunk: None,
        };
        self.confirm_discard(op, title, window, cx);
    }

    /// Push, pull, or publish, whichever the branch's state calls for.
    pub(super) fn sync_branch(&mut self, cx: &mut Context<Self>) {
        let Some(sync) = self.state.repository.snapshot().ready().map(|s| sync_of(s)) else {
            return;
        };
        if let (Some(op), None) = (sync.op, sync.blocker) {
            self.git_write(op, cx);
        }
    }

    pub(super) fn push(&mut self, cx: &mut Context<Self>) {
        if self
            .state
            .repository
            .snapshot()
            .ready()
            .is_some_and(|s| sync_of(s).can_push())
        {
            self.git_write(WriteOp::Push, cx);
        }
    }

    /// The Pull menu item: only when the branch is behind and has not diverged.
    pub(super) fn pull(&mut self, cx: &mut Context<Self>) {
        let Some(sync) = self.state.repository.snapshot().ready().map(|s| sync_of(s)) else {
            return;
        };
        if sync.op == Some(WriteOp::Pull) {
            self.git_write(WriteOp::Pull, cx);
        }
    }

    /// The branch against its upstream, with Fetch and Push or Publish.
    fn sync_row(&self, busy: bool, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let sync = sync_of(self.state.repository.snapshot().ready()?);
        let (label, description) = match sync.op {
            Some(WriteOp::Publish) => (
                "Publish",
                "Push this branch to its remote and track it there.",
            ),
            Some(WriteOp::Pull) => (
                "Pull",
                "Fetch and move this branch forward to its upstream. Never merges or rebases.",
            ),
            _ => ("Push", "Push commits to the remote. Hooks run."),
        };
        Some(
            row()
                .gap_1()
                .child(
                    div()
                        .id("sync-state")
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(rgb(colors().subtle))
                        .when_some(sync.upstream, |el, up| {
                            el.aria_description(format!("Upstream {up}"))
                        })
                        .child(sync.label),
                )
                .when(sync.fetch, |el| {
                    el.child(
                        button("fetch", "Fetch")
                            .aria_description("Fetch from the remote. Nothing local changes.")
                            .disabled(busy)
                            .on_activate(cx, |this, _, cx| this.git_write(WriteOp::Fetch, cx)),
                    )
                })
                .when(sync.op.is_some(), |el| {
                    el.child(
                        button("push", label)
                            .aria_description(sync.blocker.unwrap_or(description))
                            .disabled(busy || sync.blocker.is_some())
                            .on_activate(cx, |this, _, cx| this.sync_branch(cx)),
                    )
                }),
        )
    }

    /// Submit from the message field, or take the user there.
    pub(super) fn commit_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel_recorded() {
            return;
        }
        let field = self.workspace.commit_message.focus_handle(cx);
        if shortcut_submits(field.is_focused(window), self.commit_blocker(cx)) {
            self.commit_staged(cx);
            return;
        }
        self.show_tab(super::Workspace::Changes, window, cx);
        window.focus(&field, cx);
        cx.notify();
    }

    /// A thread is running in this checkout, so its edits may be half done.
    pub(super) fn running_here(&self) -> bool {
        let Some(root) = self.state.repository.snapshot().ready().map(|s| &s.root) else {
            return false;
        };
        self.host.connection.checkout_has_run(root)
    }

    /// Stage-all controls, the message field, Commit, and the last result.
    pub(super) fn commit_box(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let write = self.state.repository.write();
        let busy = write.busy();
        let staged = self.staged_count();
        let unstaged = self.state.repository.unstaged();
        let blocker = self.commit_blocker(cx);
        let note = write.note.clone();
        column()
            .id("commit-box")
            .role(Role::Group)
            .aria_label("Commit")
            .audited()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .gap_2()
            .border_t_1()
            .border_color(rgb(colors().border))
            .children(self.sync_row(busy, cx))
            .when(
                self.workspace.turn_review.target.is_none() || self.workspace.turn_review.current,
                |el| {
                    let stage = unstaged > 0;
                    let unstage = staged > 0;
                    el.when(stage || unstage, |el| {
                        el.child(
                            row()
                                .w_full()
                                .gap_1()
                                // Stage all sits at the left and Unstage all at the
                                // right, so neither moves when the other goes.
                                .when(stage, |el| {
                                    el.child(
                                        button("stage-all", "Stage all")
                                            .disabled(busy)
                                            .on_activate(cx, |this, _, cx| {
                                                this.git_write(WriteOp::StageAll, cx)
                                            }),
                                    )
                                })
                                .when(unstage, |el| {
                                    el.child(
                                        button("unstage-all", "Unstage all")
                                            .ml_auto()
                                            .disabled(busy)
                                            .on_activate(cx, |this, _, cx| {
                                                this.git_write(WriteOp::UnstageAll, cx)
                                            }),
                                    )
                                }),
                        )
                    })
                },
            )
            .child(
                div()
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        if this.workspace.commit_message.read(cx).is_composing() {
                            return;
                        }
                        // Plain Return only; modified Return is left to the field.
                        if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                            this.commit_staged(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(self.workspace.commit_message.clone()),
            )
            .child(
                // The count lives on the button, where it fits at any width.
                toned_button(
                    "commit",
                    match staged {
                        0 => "Commit".to_owned(),
                        1 => "Commit 1 file".to_owned(),
                        n => format!("Commit {n} files"),
                    },
                    // The filled button is the one that can act. A faded fill
                    // reads as a smudge, so one that cannot act is an outline
                    // in hint text, and hover says what is missing.
                    if blocker.is_some() {
                        Tone::Filled
                    } else {
                        Tone::Primary
                    },
                )
                .w_full()
                .justify_center()
                .aria_description(blocker.unwrap_or("Commit the staged changes. Hooks run."))
                .when_some(blocker, |button, blocker| {
                    button
                        .text_color(rgb(colors().subtle))
                        .cursor_default()
                        .a11y_synthetic_children(|builder| {
                            builder.parent_node().set_disabled();
                        })
                        .tooltip(move |_, cx| {
                            cx.new(|_| super::thread_controls::TextTooltip(blocker.to_owned()))
                                .into()
                        })
                })
                .on_activate(cx, |this, _, cx| this.commit_staged(cx)),
            )
            .when(self.running_here(), |el| {
                el.child(tag(
                    "commit-running-warning",
                    "A thread is running in this checkout; its edits may be unfinished.",
                    colors().amber,
                ))
            })
            .when(busy, |el| {
                el.child(tag(
                    "commit-git-working",
                    "Git is working…",
                    colors().subtle,
                ))
            })
            .when_some(note.filter(|_| !busy), |el, (note, failed)| {
                // Once it has been up for five seconds a plain success keeps its
                // row but stops drawing, so nothing near it moves.
                let gone = write.note_expired && write.note_is_transient();
                el.child(
                    row()
                        .gap_1()
                        .when(gone, |el| el.invisible())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(11.))
                                .text_color(rgb(if failed {
                                    colors().red
                                } else {
                                    colors().subtle
                                }))
                                .child(note),
                        )
                        .when_some(write.undo.clone(), |el, backup| {
                            el.child(
                                button("undo-discard", "Undo")
                                    .aria_description("Put the discarded file back as it was.")
                                    .on_activate(cx, move |this, _, cx| {
                                        this.git_write(WriteOp::Restore(backup.clone()), cx)
                                    }),
                            )
                        }),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::change_paths;
    use plait_client::model::Change;
    use std::path::PathBuf;

    #[test]
    fn shortcut_submits_only_from_a_ready_message_field() {
        for (focused, message, staged, submits) in [
            (true, "Fix typo", 1, true),
            (false, "Fix typo", 1, false),
            (true, "  ", 1, false),
            (true, "Fix typo", 0, false),
        ] {
            let blocker = super::commit_blocker(false, 0, staged, message);
            assert_eq!(super::shortcut_submits(focused, blocker), submits);
        }
    }

    #[test]
    fn a_rename_stages_both_of_its_paths() {
        let mut change = Change {
            path: PathBuf::from("new.rs"),
            original: None,
            index: b'R',
            worktree: b' ',
        };
        assert_eq!(change_paths(&change), [PathBuf::from("new.rs")]);
        change.original = Some(PathBuf::from("old.rs"));
        assert_eq!(
            change_paths(&change),
            [PathBuf::from("new.rs"), PathBuf::from("old.rs")]
        );
    }
}
