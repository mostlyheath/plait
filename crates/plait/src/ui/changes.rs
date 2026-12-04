use super::{Plait, theme::*, thread_controls::TextTooltip};
use gpui::{prelude::*, *};
use plait_client::{
    git::WriteOp,
    model::{Change, DiffKind, DiffLine, DiffMode},
    patch::PatchRow,
    state::Load,
};
use std::sync::Arc;

/// Row height for diff lines and file headings: 9 points of leading over the
/// code size (21 at 12, 22 at 13, 23 at 14) so 13- and 14-point faces fit
/// without clipping while keeping uniform_list rows equal height.
fn diff_line_height() -> f32 {
    code_size() + 9.
}

const PATCH_CHANGED: &str =
    "The patch changed. Showing its current contents without the old selection.";

pub(super) fn diff_limit_notice(recorded: bool) -> (&'static str, &'static str) {
    if recorded {
        (
            "Limited",
            "This recorded preview reached the 512 KiB or 10,000-line limit.",
        )
    } else {
        (
            "Preview limited to 512 KiB / 10,000 lines. Repository files are unchanged.",
            "The preview is limited; repository files are unchanged.",
        )
    }
}

/// Lines picked in the Changes diff by clicking line numbers. It applies only
/// while the same file and side are shown; another file ignores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LinePick {
    pub checkout: plait_client::state::CheckoutId,
    pub epoch: u64,
    pub path: std::path::PathBuf,
    pub mode: DiffMode,
    pub anchor: usize,
    pub end: usize,
}

impl LinePick {
    pub(super) fn range(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.min(self.end)..=self.anchor.max(self.end)
    }
}

/// The line-number hint under the Changes diff. It is offered the first time
/// the panel shows the diff in a run of the app, and stays for that visit;
/// after that only Counts and Hints brings it back. Memory only, never stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ChangesHint {
    #[default]
    Unseen,
    Showing,
    Spent,
}

impl ChangesHint {
    /// The diff is drawn: the first drawing starts the visit.
    fn drawn(self) -> Self {
        match self {
            Self::Unseen => Self::Showing,
            other => other,
        }
    }

    /// The panel moved to another tab or closed: the visit is over.
    pub(super) fn left(self) -> Self {
        match self {
            Self::Showing => Self::Spent,
            other => other,
        }
    }
}

/// What a diff offers beyond reading. History passes the default: none.
#[derive(Default)]
pub(super) struct DiffControls {
    /// Hunk buttons on `@@` lines.
    hunks: Option<HunkTarget>,
    /// Line numbers can be clicked to pick lines; `Some(None)` before any pick.
    pick: Option<Option<std::ops::RangeInclusive<usize>>>,
    /// Shown above the footer while lines are picked.
    bar: Option<AnyElement>,
}

/// File name first, so truncation removes the directory before the name.
/// What staging does to this file, in words. For an unmerged file, staging
/// is how Git records the conflict as resolved.
fn stage_verb(change: &Change, stage: bool) -> &'static str {
    match (stage, change.conflicted()) {
        (true, true) => "Mark resolved",
        (true, false) => "Stage",
        (false, _) => "Unstage",
    }
}

/// Where a diff's hunks stage to, captured once per frame for visible rows.
pub(super) struct HunkTarget {
    checkout: plait_client::state::CheckoutId,
    epoch: u64,
    path: std::path::PathBuf,
    mode: DiffMode,
    busy: bool,
}

/// Shown on hover beside a hunk's `@@` line; built only for visible rows.
fn hunk_button(target: &HunkTarget, hunk: usize, header: &str, cx: &mut Context<Plait>) -> Control {
    let owner = target.checkout;
    let epoch = target.epoch;
    let stage = target.mode == DiffMode::Unstaged;
    let op = WriteOp::Hunk {
        path: target.path.clone(),
        from: target.mode,
        index: hunk,
        header: header.to_owned(),
    };
    quiet_button(
        ("hunk-stage", hunk),
        if stage { "Stage hunk" } else { "Unstage hunk" },
        "diff-hunk",
    )
    .h(px(diff_line_height() - 2.))
    .font_family(ui_font())
    .text_size(px(11.))
    .disabled(target.busy)
    .on_activate(cx, move |this, _, cx| {
        if this.state.checkout_id() == owner && this.state.repository.epoch() == epoch {
            this.git_write(op.clone(), cx);
        }
    })
}

/// Beside Stage hunk on unstaged hunks; asks before anything is lost.
fn discard_hunk_button(
    target: &HunkTarget,
    hunk: usize,
    header: &str,
    digest: Option<&str>,
    cx: &mut Context<Plait>,
) -> Control {
    let owner = target.checkout;
    let epoch = target.epoch;
    let op = WriteOp::Discard {
        guard: Some(plait_protocol::git::write::DiscardGuard {
            digest: digest.map(str::to_owned),
        }),
        path: target.path.clone(),
        untracked: false,
        hunk: Some((hunk, header.to_owned())),
    };
    let name = target.path.file_name().map_or_else(
        || target.path.to_string_lossy().into_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    quiet_button(("hunk-discard", hunk), "Discard hunk…", "diff-hunk")
        .h(px(diff_line_height() - 2.))
        .font_family(ui_font())
        .text_size(px(11.))
        .disabled(target.busy)
        .on_activate(cx, move |this, window, cx| {
            if this.state.checkout_id() != owner || this.state.repository.epoch() != epoch {
                return;
            }
            this.confirm_discard(
                op.clone(),
                format!("Discard this hunk in {name}?"),
                window,
                cx,
            )
        })
}

/// A patch line's text.
fn line_text(line: &DiffLine) -> AnyElement {
    SharedString::from(line.text.clone()).into_any_element()
}

/// Where one file of a commit's patch begins: its name, then its directory,
/// as the changed-file list shows them. It stands for the file's `diff` line.
fn file_heading(line: usize, name: &Arc<str>, directory: &Arc<str>) -> AnyElement {
    let path = if directory.is_empty() {
        name.to_string()
    } else {
        format!("{directory}/{name}")
    };
    row()
        .id(("diff-file", line))
        .role(Role::Heading)
        .aria_label(path)
        .audited()
        .w_full()
        .h(px(diff_line_height()))
        .px_4()
        .bg(rgb(colors().rail))
        .border_t_1()
        .border_color(rgb(colors().border))
        .text_size(px(12.))
        .child(
            div()
                .flex_shrink_0()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(colors().text))
                .child(SharedString::from(name.clone())),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(11.))
                .text_color(rgb(colors().subtle))
                .child(SharedString::from(directory.clone())),
        )
        .into_any_element()
}

impl Plait {
    fn diff_header(&self, cx: &mut Context<Self>) -> Option<Div> {
        let repo = &self.state.repository;
        let key = repo.selected_diff()?;
        let change = repo.snapshot().ready()?.changes.get(key.file)?;
        let index = key.file;
        let mode = |id: &'static str, label: &'static str, mode: DiffMode| {
            segment(id, label, key.mode == mode).on_click(
                cx.listener(move |this, _, window, cx| this.select_file(index, mode, window, cx)),
            )
        };
        let shown_side_present = if key.mode == DiffMode::Unstaged {
            change.unstaged()
        } else {
            change.staged()
        };
        /// Room the path and the side switch need before the actions wrap.
        const LEAD: f32 = 260.;
        // The file and the side being shown come first, then what can be
        // done to that side.
        let in_panel = self.panel_is_open();
        let lead = row()
            .flex_wrap()
            .flex_1()
            .min_w(px(if in_panel { 0. } else { LEAD }))
            .gap_2()
            .when(!in_panel, |el| {
                el.child(
                    column()
                        .flex_1()
                        // The path stays readable when the header is crowded.
                        .min_w(px(96.))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(change.display_path()),
                        )
                        .when_some(change.original.as_ref(), |el, original| {
                            el.child(
                                tag(
                                    "diff-renamed-from",
                                    format!("Renamed from {}", original.to_string_lossy()),
                                    colors().subtle,
                                )
                                .truncate(),
                            )
                        }),
                )
            })
            .when(self.workspace.turn_review.target.is_some(), |el| {
                el.child(self.recorded_switch(cx))
            })
            // The switch is for a file with both sides, or one whose shown side
            // has gone, so the other is always one click away. With one side
            // the diff is that side and there is nothing to choose.
            .when(
                (change.staged() && change.unstaged()) || !shown_side_present,
                |el| {
                    el.child(
                        segmented()
                            .flex_shrink_0()
                            .child(mode("unstaged", "Unstaged", DiffMode::Unstaged))
                            .child(mode("staged", "Staged", DiffMode::Staged)),
                    )
                },
            );
        let actions = row()
            .flex_shrink_0()
            .ml_auto()
            .gap_2()
            // A deleted file has nothing left to open.
            .when(super::ways_out::on_disk(change), |el| {
                if plait_client::markdown::document::markdown_path(&change.path) {
                    el.child(self.checkout_document_button(change.path.clone(), cx))
                } else if !in_panel {
                    let path = change.path.clone();
                    el.child(
                        button("diff-open-file", "Open")
                            .aria_label(format!("Open {} in Files", change.display_path()))
                            .on_activate(cx, move |this, window, cx| {
                                this.open_file_in_view(path.clone(), window, cx)
                            }),
                    )
                } else {
                    el
                }
            })
            .when(!in_panel && super::ways_out::on_disk(change), |el| {
                el.child(super::ways_out::editor_button(
                    "diff-editor",
                    &change.display_path(),
                    self.shortcut_aria("file.open_in_editor"),
                    self.host_is_local(),
                    false,
                    cx,
                ))
            })
            .child({
                let stage = key.mode == DiffMode::Unstaged;
                let possible = if stage {
                    change.unstaged()
                } else {
                    change.staged()
                };
                button(
                    "diff-stage",
                    match stage_verb(change, stage) {
                        "Stage" => "Stage file",
                        "Unstage" => "Unstage file",
                        verb => verb,
                    },
                )
                .disabled(!possible || repo.write().busy())
                .on_activate(cx, move |this, _, cx| this.stage_change(index, stage, cx))
            })
            // Only the unstaged side can be thrown away; staged work is kept.
            .when(
                key.mode == DiffMode::Unstaged && change.unstaged() && !change.conflicted(),
                |el| {
                    el.child(
                        toned_button(
                            "diff-discard",
                            if change.index == b'?' {
                                "Delete…"
                            } else {
                                "Discard…"
                            },
                            Tone::Danger,
                        )
                        // Plain text; red only when the pointer or focus is on
                        // it. It still asks before it discards.
                        .disabled(repo.write().busy())
                        .on_activate(cx, move |this, window, cx| {
                            this.discard_file(index, window, cx)
                        }),
                    )
                },
            );
        Some(
            // One 44-point line where there is room. In a narrow window the
            // actions wrap beneath, so no control runs off the edge.
            row()
                .min_h(px(if in_panel { 32. } else { 44. }))
                .px_2()
                .py(px(if in_panel { 0. } else { 6. }))
                .gap_x_2()
                .gap_y(px(2.))
                .flex_wrap()
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgb(colors().border))
                .child(lead)
                .child(actions),
        )
    }

    fn diff_view(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.state.repository.diff() {
            Load::Empty => empty(
                "Nothing to compare",
                "Select a changed file to see its staged and unstaged changes separately.",
            )
            .into_any_element(),
            Load::Loading => empty(
                "Reading diff…",
                "The file preview is loading in the background.",
            )
            .into_any_element(),
            Load::Error(error) => empty(
                "Cannot read diff",
                format!("{error}\nRefresh to read the latest repository state."),
            )
            .into_any_element(),
            Load::Ready(diff) => {
                let picked = self.current_pick(diff.lines.len());
                let bar = picked.as_ref().map(|pick| self.pick_bar(pick, cx));
                self.diff_lines(
                    "diff-lines",
                    diff.clone(),
                    &self.workspace.diff_scroll,
                    self.changes_hint_visible()
                        .then_some("Click line numbers to ask · ⌥↑ ⌥↓ switch file"),
                    DiffControls {
                        hunks: self.hunk_target(),
                        pick: Some(picked.map(|pick| pick.range())),
                        bar,
                    },
                    cx,
                )
            }
        }
    }

    /// Counts and Hints always brings the hint; otherwise it is the first
    /// visit's. Drawing the diff is what starts that visit.
    fn changes_hint_visible(&self) -> bool {
        let state = self.changes_hint.get().drawn();
        self.changes_hint.set(state);
        self.preferences.value.shown().counts_and_hints || state == ChangesHint::Showing
    }

    /// The pick, if it belongs to the file and side on screen.
    pub(super) fn current_pick(&self, lines: usize) -> Option<LinePick> {
        let pick = self.workspace.line_pick.as_ref()?;
        let repo = &self.state.repository;
        let key = repo.selected_diff()?;
        let change = repo.snapshot().ready()?.changes.get(key.file)?;
        (pick.checkout == self.state.checkout_id()
            && pick.epoch == repo.epoch()
            && change.path == pick.path
            && key.mode == pick.mode
            && pick.range().end() < &lines)
            .then(|| pick.clone())
    }

    /// Click picks a line, Shift-click extends from it, and clicking a lone
    /// picked line clears it.
    pub(super) fn pick_line(&mut self, index: usize, extend: bool, cx: &mut Context<Self>) {
        let repo = &self.state.repository;
        let Some(key) = repo.selected_diff() else {
            return;
        };
        let Some(change) = repo
            .snapshot()
            .ready()
            .and_then(|s| s.changes.get(key.file))
        else {
            return;
        };
        let lines = match &repo.diff() {
            Load::Ready(diff) => diff.lines.len(),
            _ => return,
        };
        let current = self.current_pick(lines);
        self.workspace.line_pick = match current {
            Some(pick) if extend => Some(LinePick { end: index, ..pick }),
            Some(pick) if pick.anchor == index && pick.end == index => None,
            _ => Some(LinePick {
                checkout: self.state.checkout_id(),
                epoch: repo.epoch(),
                path: change.path.clone(),
                mode: key.mode,
                anchor: index,
                end: index,
            }),
        };
        cx.notify();
    }

    /// Ask the selected thread about the picked lines: quote them into its
    /// composer and go there. Nothing is sent until the user sends it.
    pub(super) fn ask_about_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Load::Ready(diff) = &self.state.repository.diff() else {
            return;
        };
        let Some(pick) = self.current_pick(diff.lines.len()) else {
            return;
        };
        let Some(composer) = self
            .host
            .thread
            .selected
            .as_ref()
            .and_then(|id| self.workspace.composers.get(id))
            .cloned()
        else {
            return;
        };
        let side = match pick.mode {
            DiffMode::Unstaged => "unstaged",
            DiffMode::Staged => "staged",
        };
        let path = pick.path.to_string_lossy();
        let Some(quote) = plait_client::review::quote(&path, side, &diff.lines[pick.range()])
        else {
            return;
        };
        if !composer.update(cx, |composer, cx| composer.append_block(&quote, window, cx)) {
            self.notice = Some("This thread cannot take a message right now.".into());
            return cx.notify();
        }
        self.workspace.line_pick = None;
        self.show_tab(super::Workspace::Conversation, window, cx);
        cx.notify();
    }

    fn pick_bar(&self, pick: &LinePick, cx: &mut Context<Self>) -> AnyElement {
        let range = pick.range();
        let count = range.end() - range.start() + 1;
        let thread = self.host.thread.selected.is_some();
        row()
            .h(px(36.))
            .px_4()
            .gap_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(colors().border))
            .bg(rgb(colors().rail))
            .text_size(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(colors().muted))
                    .child(if thread {
                        format!(
                            "{count} {} picked · Shift-click a line number to extend",
                            if count == 1 { "line" } else { "lines" }
                        )
                    } else {
                        "Select a thread to ask about these lines.".into()
                    }),
            )
            .child(
                toned_button("pick-ask", "Ask about this", Tone::Filled)
                    .disabled(!thread)
                    .on_activate(cx, |this, window, cx| this.ask_about_pick(window, cx)),
            )
            .child(
                button("pick-clear", "Clear").on_activate(cx, |this, _, cx| {
                    this.workspace.line_pick = None;
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    /// The selected file, if its hunks can be staged one at a time. Renames,
    /// new files, and conflicts stage whole.
    fn hunk_target(&self) -> Option<HunkTarget> {
        let repo = &self.state.repository;
        let key = repo.selected_diff()?;
        let change = repo.snapshot().ready()?.changes.get(key.file)?;
        let whole = change.index == b'?' || change.original.is_some() || change.conflicted();
        (!whole).then(|| HunkTarget {
            checkout: self.state.checkout_id(),
            epoch: self.state.repository.epoch(),
            path: change.path.clone(),
            mode: key.mode,
            busy: repo.write().busy(),
        })
    }

    /// A patch as numbered, colored lines, virtualized. Shared by Changes and History.
    pub(super) fn diff_lines(
        &self,
        id: &'static str,
        diff: std::sync::Arc<plait_client::model::Diff>,
        scroll: &UniformListScrollHandle,
        hint: Option<&'static str>,
        controls: DiffControls,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let DiffControls { hunks, pick, bar } = controls;
        {
            {
                // The footer counts the real patch; the list draws its rows.
                let count = diff.lines.len();
                let rows = diff.rows.len();
                let widest = Some(diff.widest_row);
                let elapsed = diff.elapsed;
                let truncated = diff.truncated;
                let (limit_label, limit_detail) = diff_limit_notice(id == "recorded-patch");
                let size = code_size();
                let line_height = diff_line_height();
                let gutter_width = (size * 3.7).round();
                let gutter = move || {
                    div()
                        .w(px(gutter_width))
                        .flex_shrink_0()
                        .text_right()
                        .text_color(rgb(colors().subtle))
                };
                column()
                    .flex_1()
                    .min_h_0()
                    .when(
                        self.workspace.changed_patch.as_ptr() == std::sync::Arc::as_ptr(&diff),
                        |el| {
                            el.child(
                                tag("patch-restore-notice", PATCH_CHANGED, colors().muted)
                                    .px_4()
                                    .py_2()
                                    .text_size(px(12.)),
                            )
                        },
                    )
                    .when(truncated, |el| {
                        el.child(
                            div()
                                .id("diff-limit")
                                .px_4()
                                .py_2()
                                .text_size(px(12.))
                                .bg(rgb(colors().warn_fill))
                                .text_color(rgb(colors().amber))
                                .child(limit_label)
                                .aria_description(limit_detail)
                                .tooltip(move |_, cx| {
                                    cx.new(|_| TextTooltip(limit_detail.into())).into()
                                }),
                        )
                    })
                    .child(
                        uniform_list(
                            id,
                            rows,
                            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                let find = &this.workspace.diff_find;
                                let hit =
                                    (find.open && id != "commit-lines" && this.panel_is_open())
                                        .then(|| find.matches.get(find.current))
                                        .flatten();
                                range
                                    .map(|drawn| {
                                        // Clicks, hunks, and ids use the patch line.
                                        let index = match &diff.rows[drawn] {
                                            PatchRow::Line(line) => *line,
                                            PatchRow::File {
                                                line,
                                                name,
                                                directory,
                                            } => {
                                                return file_heading(*line, name, directory);
                                            }
                                        };
                                        let line = &diff.lines[index];
                                        let c = colors();
                                        // Line tints are the accent faintly over the background.
                                        let tint = |accent| mix(c.bg, accent, 0.09);
                                        let (fg, bg) = match line.kind {
                                            DiffKind::Added => (c.mint, tint(c.mint)),
                                            DiffKind::Removed => (c.red, tint(c.red)),
                                            // Neutral: blue is kept for links and focus.
                                            // A hint-tone line on the rail: it still
                                            // parts the hunks. It brightens under the
                                            // pointer; keyboard focus cannot reach it.
                                            DiffKind::Hunk => (c.subtle, c.rail),
                                            DiffKind::Header => (c.muted, c.rail),
                                            DiffKind::Context => (c.text, c.bg),
                                        };
                                        let pickable = pick.is_some()
                                            && matches!(
                                                line.kind,
                                                DiffKind::Added
                                                    | DiffKind::Removed
                                                    | DiffKind::Context
                                            );
                                        let picked = pick
                                            .as_ref()
                                            .and_then(|pick| pick.as_ref())
                                            .is_some_and(|range| range.contains(&index));
                                        let numbers = row()
                                            .id(("diff-pick", index))
                                            .gap_0()
                                            .flex_shrink_0()
                                            .child(
                                                gutter().pr_2().child(
                                                    line.old_line
                                                        .map_or(String::new(), |n| n.to_string()),
                                                ),
                                            )
                                            .child(
                                                gutter().pr_3().child(
                                                    line.new_line
                                                        .map_or(String::new(), |n| n.to_string()),
                                                ),
                                            )
                                            .when(picked, |el| el.text_color(rgb(colors().text)))
                                            .when(pickable, |el| {
                                                el.cursor_pointer()
                                                    .hover(|el| el.text_color(rgb(colors().text)))
                                                    .on_click(cx.listener(
                                                        move |this, event: &ClickEvent, _, cx| {
                                                            let extend = event.modifiers().shift;
                                                            this.pick_line(index, extend, cx)
                                                        },
                                                    ))
                                            });
                                        row()
                                            .id(("diff-line", index))
                                            .role(Role::Group)
                                            .aria_label(SharedString::from(line.text.clone()))
                                            .audited()
                                            .gap_0()
                                            .w_full()
                                            .h(px(line_height))
                                            .when(line.kind == DiffKind::Hunk, |el| {
                                                el.group("diff-hunk")
                                            })
                                            .bg(rgb(if picked {
                                                mix(c.bg, c.blue, 0.22)
                                            } else {
                                                bg
                                            }))
                                            .font_family(mono())
                                            .text_size(px(size))
                                            .line_height(px(line_height))
                                            .when(
                                                hit.is_some_and(|r| r.contains(&drawn))
                                                    && this.panel_is_open(),
                                                |el| {
                                                    el.border_l_2()
                                                        .border_color(rgb(c.blue))
                                                        .bg(rgb(c.selected))
                                                },
                                            )
                                            .child(numbers)
                                            .child(
                                                div()
                                                    .id(("diff-text", index))
                                                    .flex_shrink_0()
                                                    .pr_3()
                                                    .whitespace_nowrap()
                                                    .text_color(rgb(fg))
                                                    .when(line.kind == DiffKind::Hunk, |el| {
                                                        el.group_hover("diff-hunk", |s| {
                                                            s.text_color(rgb(c.muted))
                                                        })
                                                    })
                                                    .child(line_text(line)),
                                            )
                                            .when_some(
                                                hunks.as_ref().and_then(|target| {
                                                    let hunk =
                                                        diff.hunks.binary_search(&index).ok()?;
                                                    Some((target, hunk))
                                                }),
                                                |el, (target, hunk)| {
                                                    el.group("diff-hunk")
                                                        .child(hunk_button(
                                                            target, hunk, &line.text, cx,
                                                        ))
                                                        .when(
                                                            target.mode == DiffMode::Unstaged,
                                                            |el| {
                                                                el.child(discard_hunk_button(
                                                                    target,
                                                                    hunk,
                                                                    &line.text,
                                                                    diff.patch_digest.as_deref(),
                                                                    cx,
                                                                ))
                                                            },
                                                        )
                                                },
                                            )
                                            .into_any_element()
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .with_width_from_item(widest)
                        .with_horizontal_sizing_behavior(
                            ListHorizontalSizingBehavior::Unconstrained,
                        )
                        .track_scroll(scroll)
                        .flex_1()
                        .min_h_0(),
                    )
                    .children(bar)
                    .when(
                        self.preferences.value.shown().diagnostics || hint.is_some(),
                        |el| {
                            el.child(
                                row()
                                    .h(px(28.))
                                    .px_4()
                                    .flex_shrink_0()
                                    .justify_between()
                                    .text_size(px(11.))
                                    .text_color(rgb(colors().subtle))
                                    .when(self.preferences.value.shown().diagnostics, |el| {
                                        el.child(format!(
                                            "{count} patch lines · {} ms",
                                            elapsed.as_millis()
                                        ))
                                    })
                                    .children(hint.map(|hint| a11y_text("changes-hint", hint))),
                            )
                        },
                    )
                    .into_any_element()
            }
        }
    }

    pub(super) fn count_panel_files(&mut self, cx: &mut Context<Self>) {
        self.workspace.panel_file_counts.clear();
        self.workspace.panel_change_total = None;
        if self.panel_kind() != Some(plait_client::panel::PanelKind::Changes)
            || self.panel_recorded()
        {
            return;
        }
        let Some(snapshot) = self
            .state
            .repository
            .snapshot()
            .ready()
            .cloned()
            .filter(|s| !s.changes.is_empty())
        else {
            return;
        };
        let source = snapshot.clone();
        let backend = self.repository_backend();
        let tab = self.tabs.model.active();
        let task = cx.background_executor().spawn(async move {
            let mut labels = std::collections::HashMap::new();
            let mut totals = (0_usize, 0_usize);
            // The host's bounded line-count read accepts 500 paths at a time.
            for changes in source.changes.chunks(500) {
                let paths = changes.iter().map(|c| c.path.clone()).collect::<Vec<_>>();
                for count in backend.line_counts(&source.root, &paths)? {
                    if let (Some(added), Some(removed)) = (count.added, count.removed) {
                        totals.0 += added;
                        totals.1 += removed;
                        labels.insert(count.path, format!("+{added} −{removed}"));
                    }
                }
            }
            let total = (labels.len() == source.changes.len())
                .then(|| format!("+{} −{}", totals.0, totals.1));
            Ok::<_, String>((labels, total))
        });
        cx.spawn(async move |this, cx| {
            let counts = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.tabs.model.active() == tab
                    && this
                        .state
                        .repository
                        .snapshot()
                        .ready()
                        .is_some_and(|s| std::sync::Arc::ptr_eq(s, &snapshot))
                    && let Ok((counts, total)) = counts
                {
                    this.workspace.panel_file_counts = counts;
                    this.workspace.panel_change_total = total;
                    cx.notify();
                }
            });
        })
        .detach();
    }
    pub(super) fn panel_file_count(&self, recorded: bool) -> usize {
        if recorded {
            self.workspace
                .turn_review
                .record
                .as_ref()
                .map_or(0, |r| r.files.len())
        } else {
            self.state
                .repository
                .snapshot()
                .ready()
                .map_or(0, |s| s.changes.len())
        }
    }
    pub(super) fn select_panel_file(
        &mut self,
        index: usize,
        recorded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.panel_is_open() {
            return;
        }
        if recorded {
            self.select_recorded_file(index, window, cx);
        } else if let Some(change) = self
            .state
            .repository
            .snapshot()
            .ready()
            .and_then(|s| s.changes.get(index))
        {
            self.select_file(
                index,
                if change.unstaged() {
                    DiffMode::Unstaged
                } else {
                    DiffMode::Staged
                },
                window,
                cx,
            );
        }
        if self.panel_is_open() {
            window.focus(
                &self.panel_focus[plait_client::panes::PaneKind::Changes as usize],
                cx,
            );
        }
    }
    fn panel_file_chip(
        &self,
        index: usize,
        recorded: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let selected = if recorded {
            self.workspace.turn_review.selected
        } else {
            self.state.repository.selected_diff().map(|d| d.file)
        };
        let (name, path) = if recorded {
            let file = self
                .workspace
                .turn_review
                .record
                .as_ref()?
                .files
                .get(index)?;
            (
                format!("{} {}", file.name, file.counts),
                file.detail.clone(),
            )
        } else {
            let file = self
                .state
                .repository
                .snapshot()
                .ready()?
                .changes
                .get(index)?;
            let path = file.display_path();
            {
                let name = path.rsplit('/').next().unwrap_or(&path);
                let counts = self
                    .workspace
                    .panel_file_counts
                    .get(&file.path)
                    .map_or("", String::as_str);
                (format!("{name} {counts}"), format!("{path} {counts}"))
            }
        };
        Some(
            nav_row(("panel-file", index), path, selected == Some(index))
                .w_auto()
                .max_w(px(160.))
                .aria_selected(selected == Some(index))
                .min_w_0()
                .child(div().truncate().child(name))
                .on_activate(cx, move |this, w, cx| {
                    this.select_panel_file(index, recorded, w, cx)
                })
                .into_any_element(),
        )
    }
    pub(super) fn panel_changes(&self, recorded: bool, width: f32, cx: &mut Context<Self>) -> Div {
        let count = self.panel_file_count(recorded);
        let per_row = (width / 132.).floor().max(1.) as usize;
        let rows = count.div_ceil(per_row);
        let chips = uniform_list(
            "panel-file-chips",
            rows,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row_index| {
                        let start = row_index * per_row;
                        row().h(px(30.)).min_w_0().gap_1().children(
                            (start..(start + per_row).min(count))
                                .filter_map(|i| this.panel_file_chip(i, recorded, cx)),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .h(px(30. * rows.min(2) as f32))
        .flex_shrink_0();
        let mut switch = segmented();
        for (id, label, value) in [
            ("panel-recorded", "This turn", true),
            ("panel-uncommitted", "Uncommitted", false),
        ] {
            switch = switch.child(
                segment(id, label, value == recorded)
                    .disabled(value && self.panel_is_open() && !self.has_panel_record())
                    .on_activate(cx, move |this, w, cx| this.choose_panel_scope(value, w, cx)),
            );
        }
        let body = column()
            .flex_1()
            .min_h_0()
            .child(
                row()
                    .min_h(px(40.))
                    .px_2()
                    .flex_wrap()
                    .gap_1()
                    .child(switch)
                    // The Changes tab carries the uncommitted file count; this is
                    // the turn's own.
                    .when(recorded, |el| {
                        el.child(tag(
                            "panel-count",
                            format!("{count} {}", if count == 1 { "file" } else { "files" }),
                            colors().muted,
                        ))
                    })
                    .when_some(
                        self.workspace
                            .turn_review
                            .record
                            .as_ref()
                            .filter(|_| recorded),
                        |el, r| el.child(tag("panel-totals", r.counts.clone(), colors().subtle)),
                    )
                    // The header's toggle says the uncommitted totals when it can;
                    // only where it cannot (no thread selected) does the panel.
                    .when(!recorded && self.header_totals().is_none(), |el| {
                        el.when_some(self.workspace.panel_change_total.clone(), |el, total| {
                            el.child(tag("panel-working-totals", total, colors().subtle))
                        })
                    })
                    .when(recorded, |el| el.children(self.panel_turn_heading(cx))),
            )
            .when(recorded, |el| {
                let records = &self.workspace.turn_records;
                let line = records.selection.review_line(&records.lines);
                el.children(line.and_then(|line| self.undo_panel(line, cx)))
            })
            .when(self.workspace.turn_review.older, |el| {
                el.child(tag(
                    "panel-older-host",
                    "Older host · recorded changes unavailable",
                    colors().muted,
                ))
            })
            .child(chips)
            .when(self.workspace.diff_find.open, |el| {
                el.child(self.find_bar(super::file_view::FindIn::Changes, cx))
            });
        if recorded && self.workspace.turn_review.target.is_none() {
            body.child(empty(
                "No recorded turn",
                "This thread has no recorded diff to show.",
            ))
        } else if recorded {
            body.child(self.recorded_diff(cx))
        } else if let Load::Error(error) = self.state.repository.snapshot() {
            body.child(empty("Cannot read repository", error.clone()))
        } else if self.plain_folder_open() {
            body.child(empty("Not a Git repository", super::PLAIN_FOLDER))
        } else {
            body.children(self.diff_header(cx))
                .child(self.diff_view(cx))
                .when(self.state.repository.snapshot().ready().is_some(), |el| {
                    el.child(self.commit_box(cx))
                })
        }
    }
}

#[cfg(test)]
pub(super) fn assert_hunk_action_font(plait: &Plait, cx: &mut Context<Plait>, expected: &str) {
    for mode in [DiffMode::Unstaged, DiffMode::Staged] {
        let target = HunkTarget {
            checkout: plait.state.checkout_id(),
            epoch: plait.state.repository.epoch(),
            path: "src/main.rs".into(),
            mode,
            busy: false,
        };
        assert_eq!(
            hunk_button(&target, 0, "@@", cx)
                .text_style()
                .font_family
                .as_deref(),
            Some(expected)
        );
        if mode == DiffMode::Unstaged {
            assert_eq!(
                discard_hunk_button(&target, 0, "@@", None, cx)
                    .text_style()
                    .font_family
                    .as_deref(),
                Some(expected)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stage_verb;
    use plait_client::model::Change;
    use std::path::PathBuf;

    fn change(path: &str) -> Change {
        Change {
            path: PathBuf::from(path),
            original: None,
            index: b' ',
            worktree: b'M',
        }
    }

    #[test]
    fn staging_an_unmerged_file_is_called_marking_it_resolved() {
        let mut file = change("a.rs");
        file.index = b'U';
        file.worktree = b'U';
        assert_eq!(stage_verb(&file, true), "Mark resolved");
        file.index = b' ';
        file.worktree = b'M';
        assert_eq!(stage_verb(&file, true), "Stage");
        assert_eq!(stage_verb(&file, false), "Unstage");
    }
}
