//! Checkout context beside the thread title or below the message box.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

const GAP: f32 = 8.;
const CHIP_HEIGHT: f32 = 22.;
const LABEL_SIZE: f32 = 11.;
const TITLE_SIZE: f32 = 14.;
const TITLE_MIN: f32 = 160.;
const DRAG_MIN: f32 = 16.;
const PROJECT_CHROME: f32 = 28.; // 12-point icon, 4-point gap and two 6-point insets.
const BRANCH_CHROME: f32 = PROJECT_CHROME + 2.; // Button border.
const MACHINE_CAP: f32 = 150.;

/// The window width from which the header has room for the project and branch.
pub(super) const HEADER_CHIPS_VIEWPORT: f32 = 760.;

/// Which chips the message box draws beneath itself in an open thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BoxChips {
    /// The header names them.
    None,
    /// The header keeps only the machine.
    ProjectAndBranch,
    /// Thread tabs replace the header's chips. The machine is in the
    /// settings row; the project and branch go beneath the box.
    All,
}

/// Where the machine, project, and branch are named: in the header when it
/// has room, otherwise under the message box. Thread tabs replace the whole
/// header row, and a header under `HEADER_CHIPS_VIEWPORT` keeps only the
/// machine. The header and the box split on that one number.
pub(super) fn box_chips(tabs: bool, viewport: f32) -> BoxChips {
    if tabs {
        BoxChips::All
    } else if viewport < HEADER_CHIPS_VIEWPORT {
        BoxChips::ProjectAndBranch
    } else {
        BoxChips::None
    }
}

impl Plait {
    pub(super) fn checkout_context(
        &self,
        title: Option<String>,
        machine: bool,
        show_project: bool,
        cx: &mut Context<Self>,
    ) -> ContainerQuery {
        let project = self.active_project().name.replace(['\r', '\n'], " ");
        let project_chip = project_chip(
            &project,
            self.visible_project_checkout().display().to_string(),
        );
        let branch = self.checkout_branch().map(|(name, worktree)| {
            (
                name.replace(['\r', '\n'], " "),
                self.branch_chip(name, worktree, cx),
            )
        });
        let in_header = title.is_some();
        let machine_name = self.machine_name();
        let machine_chip = machine.then(|| self.machine_chip(cx));
        // The slot is laid out after the state and action buttons take their widths.
        container_query(move |size, window, _| {
            let reserve = title.as_ref().map_or(0., |title| {
                text_width(title, TITLE_SIZE, FontWeight::SEMIBOLD, window).min(TITLE_MIN)
                    + GAP
                    + DRAG_MIN
            });
            // The machine is named before the project and outlasts it.
            let machine_width = if machine {
                let width = text_width(&machine_name, LABEL_SIZE, FontWeight::MEDIUM, window)
                    + BRANCH_CHROME
                    + 1.;
                width.min(MACHINE_CAP)
            } else {
                0.
            };
            let room =
                f32::from(size.width) - reserve - machine_width - if machine { GAP } else { 0. };
            let branch_width = branch
                .as_ref()
                .map(|(name, _)| chip_width(name, BRANCH_CHROME, 190., window));
            let (project_width, branch_width) = if show_project {
                let project_width = chip_width(&project, PROJECT_CHROME, 160., window);
                fit_chips(room, project_width, branch_width)
            } else {
                (None, branch_width.and_then(|width| fit_branch(room, width)))
            };
            row()
                .size_full()
                .gap(px(GAP))
                .when(in_header, |el| el.pr(px(DRAG_MIN)))
                .children(title.map(title_label))
                .children(machine_chip.map(|chip| chip.flex_shrink_0().w(px(machine_width))))
                .when_some(project_width, |el, width| {
                    el.child(project_chip.w(px(width)))
                })
                .when_some(branch.zip(branch_width), |el, ((_, chip), width)| {
                    el.child(chip.w(px(width)))
                })
        })
        .h(px(CHIP_HEIGHT))
    }

    /// Whether the header draws the project chip. The machine chip is always
    /// first (step 55); the project waits for Header Chips while the open
    /// sidebar names it in the selected row.
    pub(super) fn header_shows_project(&self, cx: &App) -> bool {
        self.preferences.value.shown().header_chips || !self.sidebar_names_project(cx)
    }

    /// Whether the open sidebar lists the thread or draft on screen, under its
    /// project. A collapsed or filtered group, an archived thread, a hidden
    /// project, and Worktrees, Linear issues, and the Graph (which no row
    /// stands for) are not named there.
    fn sidebar_names_project(&self, cx: &App) -> bool {
        use super::navigation::Row;
        if !self.sidebar
            || self.worktrees_visible()
            || self.issues_visible()
            || self.graph_visible()
        {
            return false;
        }
        let rows = self.navigation_rows(cx);
        if let Some(id) = &self.host.thread.selected {
            let Some(index) = self.thread_index(id) else {
                return false;
            };
            rows.iter()
                .any(|row| matches!(row, Row::Thread(listed) if *listed == index))
        } else if self.draft.open {
            rows.iter().any(|row| matches!(row, Row::Draft))
        } else {
            // Home: the title is the project, and the switcher names the machine.
            true
        }
    }

    /// A non-interactive machine badge: glyph and name on the machine's tint fill
    /// (or the hover fill when untinted). Shared by the message box and the
    /// project settings header, each with its own element ID.
    fn machine_name_label(
        &self,
        id: &'static str,
        height: f32,
        text_size: f32,
        glyph_only: bool,
        tip: String,
    ) -> Control {
        let name = self.machine_name();
        let summary = self.machine_summary();
        let tint = self.machine_tint();
        div()
            .id(id)
            .role(Role::Label)
            .aria_label(format!("Machine: {summary}"))
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(height))
            .px(px(6.))
            .min_w_0()
            .rounded(px(ITEM_CORNER))
            .bg(rgba(machine_fill(tint)))
            .text_size(px(text_size))
            .text_color(rgb(colors().text))
            .child(
                icon("machine")
                    .size(px(12.))
                    .when_some(tint, |glyph, tint| glyph.text_color(rgb(tint))),
            )
            .when(!glyph_only, |el| {
                el.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_ellipsis_middle()
                        .child(name),
                )
            })
            .tooltip(move |_, cx| cx.new(|_| thread_controls::TextTooltip(tip.clone())).into())
            .audited()
    }

    /// The machine at the start of the message box's settings row. In a
    /// thread it is a label; a draft with several machines uses its picker
    /// instead. The glyph stays when the row is tight.
    pub(super) fn message_machine_label(&self, glyph_only: bool) -> impl IntoElement {
        let summary = self.machine_summary();
        self.machine_name_label(
            "message-box-machine",
            24.,
            12.,
            glyph_only,
            format!("{summary}. The machine for this thread."),
        )
        // Give up the name before the model and thinking controls shrink.
        .flex_shrink(8.)
    }

    /// The machine a project's settings belong to, beside the project name.
    pub(super) fn project_machine_label(&self) -> impl IntoElement {
        let summary = self.machine_summary();
        self.machine_name_label(
            "project-settings-machine",
            CHIP_HEIGHT,
            LABEL_SIZE,
            false,
            format!("{summary}. The machine this project is on."),
        )
        .flex_shrink_0()
        .max_w(px(MACHINE_CAP))
    }

    /// The window's machine, drawn before the project so it is read first.
    /// It opens the machine menu.
    pub(super) fn machine_chip(&self, cx: &mut Context<Self>) -> Control {
        let name = self.machine_name();
        let summary = self.machine_summary();
        let tip = format!("{summary}. Switch machine…");
        // A tinted machine's chip sits on a faint fill of its tint. The name
        // stays in text colour, so it reads as well as any other chip.
        let tint = self.machine_tint();
        button("checkout-machine", "")
            .map(|el| self.covered_tab_control(el))
            .gap(px(4.))
            .h(px(CHIP_HEIGHT))
            .px(px(6.))
            .min_w_0()
            .rounded(px(6.))
            .bg(rgba(machine_fill(tint)))
            .text_size(px(LABEL_SIZE))
            .text_color(rgb(colors().text))
            .aria_label(format!("Machine: {summary}"))
            .aria_keyshortcuts(self.shortcut_aria("machine.switch"))
            .child(
                icon("machine")
                    .size(px(12.))
                    .when_some(tint, |glyph, tint| glyph.text_color(rgb(tint))),
            )
            .child(chip_label("machine-name", name))
            .tooltip(move |_, cx| cx.new(|_| thread_controls::TextTooltip(tip.clone())).into())
            .on_activate(cx, |this, window, cx| this.open_machine_picker(window, cx))
    }

    pub(super) fn checkout_branch(&self) -> Option<(&str, bool)> {
        let checkout = self.visible_project_checkout();
        let worktree = self.lists().worktree(checkout);
        // The last status stands in during a refresh, so the chip holds still.
        self.state
            .repository
            .settled_snapshot()
            .filter(|snapshot| snapshot.root == *checkout && !snapshot.plain)
            .map(|snapshot| snapshot.branch.as_str())
            .or_else(|| worktree.map(|tree| tree.branch.as_str()))
            .filter(|branch| !branch.is_empty() && checkout == self.host.creation.checkout)
            .map(|branch| (branch, worktree.is_some()))
    }

    fn branch_chip(&self, branch: &str, worktree: bool, cx: &mut Context<Self>) -> Control {
        let tip = format!(
            "{} · {}",
            branch,
            self.branch_blocker().unwrap_or("Switch Branch")
        );
        button("checkout-branch", "")
            .map(|el| self.covered_tab_control(el))
            .gap(px(4.))
            .h(px(CHIP_HEIGHT))
            .px(px(6.))
            .rounded(px(6.))
            .bg(rgba(colors().hover))
            .text_size(px(LABEL_SIZE))
            .font_weight(FontWeight::NORMAL)
            .aria_label(format!("Switch Branch: {branch}"))
            .aria_keyshortcuts(self.shortcut_aria("git.switch_branch"))
            .child(icon(if worktree { "worktree" } else { "branch" }).size(px(12.)))
            .child(chip_label("branch-name", branch.replace(['\r', '\n'], " ")))
            .tooltip(move |_, cx| cx.new(|_| thread_controls::TextTooltip(tip.clone())).into())
            .on_activate(cx, |this, window, cx| this.open_branches(false, window, cx))
    }
}

/// The fill behind a machine chip: the tint at the shared alpha, or the
/// ordinary hover fill when the machine has no tint.
pub(super) fn machine_fill(tint: Option<u32>) -> u32 {
    tint.map_or(colors().hover, |tint| {
        (tint << 8) | plait_client::machine_tint::TINT_FILL_ALPHA
    })
}

fn project_chip(project: &str, path: String) -> Stateful<Div> {
    row()
        .id("checkout-project")
        .flex_shrink_0()
        .gap(px(4.))
        .h(px(CHIP_HEIGHT))
        .px(px(6.))
        .rounded(px(6.))
        .bg(rgba(colors().hover))
        .text_size(px(LABEL_SIZE))
        .text_color(rgb(colors().muted))
        .child(icon("folder").size(px(12.)))
        .child(chip_label("project-name", project.to_owned()))
        .tooltip(move |_, cx| {
            cx.new(|_| thread_controls::TextTooltip(path.clone()))
                .into()
        })
}

fn chip_label(id: &'static str, name: String) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_ellipsis_middle()
        .child(a11y_text(id, name))
}

pub(super) fn title_label(title: String) -> Stateful<Div> {
    div()
        .id("header-title")
        .min_w_0()
        .truncate()
        .text_size(px(TITLE_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(colors().strong))
        .child(a11y_text("title", title.clone()))
        .tooltip(move |_, cx| {
            cx.new(|_| thread_controls::TextTooltip(title.clone()))
                .into()
        })
}

fn text_width(text: &str, size: f32, weight: FontWeight, window: &Window) -> f32 {
    let mut run = window.text_style().to_run(text.len());
    run.font.weight = weight;
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), px(size), &[run], None);
    f32::from(line.width).ceil()
}

struct ChipWidth {
    preferred: f32,
    minimum: f32,
}

fn chip_width(name: &str, chrome: f32, cap: f32, window: &Window) -> ChipWidth {
    let measure = |label: &str| text_width(label, LABEL_SIZE, FontWeight::NORMAL, window) + chrome;
    let preferred = measure(name).min(cap);
    // GPUI's middle ellipsis gives the prefix about twice the space of the suffix.
    let mut letters = name.grapheme_indices(true);
    let minimum = match (letters.nth(5), letters.nth_back(3)) {
        (Some((i, sixth)), Some((j, _))) if i + sixth.len() < j => {
            measure(&format!("{}…{}", &name[..i + sixth.len()], &name[j..])).min(preferred)
        }
        _ => preferred,
    };
    ChipWidth { preferred, minimum }
}

/// The branch alone: it keeps its place when it fits at its shortest.
fn fit_branch(room: f32, branch: ChipWidth) -> Option<f32> {
    (room >= branch.minimum).then(|| branch.preferred.min(room))
}

fn fit_chips(
    room: f32,
    project: ChipWidth,
    branch: Option<ChipWidth>,
) -> (Option<f32>, Option<f32>) {
    if room < project.minimum {
        return (None, None);
    }
    if let Some(branch) = branch
        && room >= project.minimum + GAP + branch.minimum
    {
        let branch = branch.preferred.min(room - GAP - project.minimum);
        return (
            Some(project.preferred.min(room - GAP - branch)),
            Some(branch),
        );
    }
    (Some(project.preferred.min(room)), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[core::prelude::v1::test]
    fn the_box_names_what_the_header_does_not() {
        // Thread tabs replace the header's chips at any width.
        assert_eq!(box_chips(true, 1400.), BoxChips::All);
        assert_eq!(box_chips(true, 700.), BoxChips::All);
        // A wide header names all three.
        assert_eq!(box_chips(false, 1400.), BoxChips::None);
        assert_eq!(box_chips(false, 760.), BoxChips::None);
        // A narrow header keeps only the machine.
        assert_eq!(box_chips(false, 759.), BoxChips::ProjectAndBranch);
    }

    #[core::prelude::v1::test]
    fn a_machine_chip_fills_with_its_tint_or_the_hover_fill() {
        let tint = 0x123456;
        assert_eq!(
            machine_fill(Some(tint)),
            (tint << 8) | plait_client::machine_tint::TINT_FILL_ALPHA
        );
        assert_eq!(machine_fill(None), colors().hover);
    }
}
