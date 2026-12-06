use super::{
    OpenRepository, Plait, host::WatchLease, text_field::TextField, theme::*,
    thread_controls::TextTooltip,
};
use gpui::{prelude::*, *};
use plait_client::{
    elsewhere::Elsewhere,
    host::{Request, ThreadReply, ThreadSummary},
    navigation as nav,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) struct Navigation {
    cached_rows: HashMap<String, (ThreadRowFlags, Entity<ThreadCard>)>,
    cached_rows_revision: Option<u64>,
    row_cache: RefCell<RowCache>,
    layout: RefCell<TreeLayout>,
    pub scroll: ListState,
    /// Folded projects. The same path on another machine is another project.
    pub collapsed: HashSet<(plait_client::machines::MachineId, PathBuf)>,
    /// Folded projects that are only on other machines, by their key.
    pub(super) elsewhere_collapsed: HashSet<String>,
    pub available: HashMap<PathBuf, bool>,
    pub archived: bool,
    pub rename: Option<(String, Entity<TextField>)>,
    pub menu: Option<String>,
    pub(super) pinning_elsewhere: Option<(plait_client::machines::MachineId, u64)>,
    /// A row menu takes focus on its first item when it opens, so Escape
    /// reaches it before the message box's bindings. Escape gives focus back to
    /// `menu_return`. The handle is made on first use.
    pub menu_focus: Option<FocusHandle>,
    menu_panel: Option<FocusHandle>,
    popover_blur: Option<Subscription>,
    pub menu_return: Option<FocusHandle>,
    /// The thread the archive shortcut is asking about, and the unsaved state of
    /// the card's "Remember this setting" box. The focus handle is made on first use.
    pub confirm_archive: Option<String>,
    pub remember_archive: bool,
    pub archive_focus: Option<FocusHandle>,
    pub managing: Option<ThreadManagement>,
    management_generation: u64,
    pub error: Option<String>,
    pub loading: bool,
    pub generation: u64,
    pub watch: Option<WatchLease>,
}

impl Navigation {
    pub fn new() -> Self {
        Self {
            cached_rows: HashMap::new(),
            cached_rows_revision: None,
            row_cache: RefCell::new(RowCache::default()),
            layout: RefCell::new(TreeLayout::default()),
            scroll: ListState::new(0, ListAlignment::Top, px(120.)),
            collapsed: HashSet::new(),
            elsewhere_collapsed: HashSet::new(),
            available: HashMap::new(),
            archived: false,
            rename: None,
            menu: None,
            pinning_elsewhere: None,
            menu_focus: None,
            menu_panel: None,
            popover_blur: None,
            menu_return: None,
            confirm_archive: None,
            remember_archive: false,
            archive_focus: None,
            managing: None,
            management_generation: 0,
            error: None,
            loading: false,
            generation: 0,
            watch: None,
        }
    }
}

#[derive(Default)]
struct RowCache {
    key: Option<RowCacheKey>,
    needs_me: usize,
    activity: nav::MachineActivity,
    indices: HashMap<String, usize>,
    indices_revision: Option<u64>,
    projects: Option<HashMap<PathBuf, usize>>,
    rows: Rc<Vec<Row>>,
    filtered: Vec<usize>,
    dividers: Rc<HashSet<usize>>,
    /// What the other saved machines add, and what it was built from.
    elsewhere: Rc<Elsewhere>,
    elsewhere_key: Option<ElsewhereKey>,
    /// The listed other machines' threads that need the person.
    needs_elsewhere: Rc<Vec<usize>>,
    #[cfg(test)]
    recomputations: usize,
}

/// What `RowCache::elsewhere` was built from: the links' revision, the
/// window's own workspace revision, and the window's machine. The projects
/// the window lists are the fourth part; a change to them clears the key.
type ElsewhereKey = (u64, u64, plait_client::machines::MachineId);

#[derive(PartialEq, Eq)]
struct RowCacheKey {
    threads_revision: u64,
    archived: bool,
    draft: bool,
    checkout: PathBuf,
    automations_supported: bool,
    automations_revision: u64,
    automations_collapsed: bool,
    automations_loading: bool,
    /// What the other machines list changed.
    links: u64,
    all_machines: bool,
    /// Thread Models changes every card's height, so the list measures again.
    thread_models: bool,
}

impl Navigation {
    #[cfg(test)]
    pub(super) fn cached_row_flags(&self, id: &str) -> Option<(bool, bool)> {
        self.cached_rows
            .get(id)
            .map(|(key, _)| (key.unread, key.worktree))
    }

    #[cfg(test)]
    pub(super) fn row_recomputations(&self) -> usize {
        self.row_cache.borrow().recomputations
    }

    pub(super) fn invalidate_rows(&self) {
        self.row_cache.borrow_mut().key = None;
    }

    pub(super) fn invalidate_projects(&self) {
        let mut cache = self.row_cache.borrow_mut();
        cache.key = None;
        cache.projects = None;
        cache.elsewhere_key = None;
    }

    pub(super) fn update_cached_list_flags(
        &mut self,
        lists: &nav::Preferences,
        cx: &mut Context<Plait>,
    ) {
        self.invalidate_rows();
        for (id, (key, view)) in &mut self.cached_rows {
            let unread = lists.unread.contains(id);
            let worktree = lists.worktree(&key.checkout).is_some();
            if key.unread != unread || key.worktree != worktree {
                key.unread = unread;
                key.worktree = worktree;
                view.update(cx, |_, cx| cx.notify());
            }
        }
    }
}

#[derive(Clone)]
struct ThreadRowFlags {
    checkout: PathBuf,
    unread: bool,
    worktree: bool,
}
struct ThreadCard {
    owner: WeakEntity<Plait>,
    id: SharedString,
    focus: FocusHandle,
    title: Option<Entity<CardTitle>>,
    counts: Option<(u64, u64)>,
    label: Option<CountLabel>,
}

// Only the mark and text are cached. The tree item, count button and other
// controls still contribute their focus targets and accessibility nodes on every frame.
#[derive(PartialEq, Eq)]
struct CardTitle {
    interface_font: plait_client::preferences::InterfaceFont,
    text: String,
    state: nav::ThreadRowState,
    connected: bool,
    reduced_motion: bool,
    mark_color: u32,
    text_color: u32,
}

impl Render for CardTitle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        row()
            .w_full()
            .h_full()
            .gap(px(2.))
            .child(
                row()
                    .w(px(13.))
                    .justify_center()
                    .flex_shrink_0()
                    .child(card_mark(
                        self.state,
                        self.mark_color,
                        px(7.),
                        self.connected,
                    )),
            )
            .child(
                title(self.text.clone())
                    .text_size(px(12.))
                    .text_color(rgb(self.text_color))
                    .when(
                        !matches!(
                            self.state,
                            nav::ThreadRowState::Queued(_) | nav::ThreadRowState::Other
                        ),
                        |el| el.font_weight(FontWeight::MEDIUM),
                    ),
            )
    }
}

struct CountLabel {
    text: SharedString,
    show: SharedString,
    hide: SharedString,
}

impl CountLabel {
    fn new(text: String) -> Self {
        Self {
            show: format!("{text}, show agents").into(),
            hide: format!("{text}, hide agents").into(),
            text: text.into(),
        }
    }
}

impl Render for ThreadCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .clone()
            .update(cx, |p, cx| p.thread_card(self, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum RowId {
    Project(PathBuf),
    Thread(String),
    /// A project only on other machines, by its key.
    ElsewhereProject(String),
    /// A thread on another machine.
    Elsewhere(plait_client::machines::MachineId, String),
    Draft,
    AutomationsHeader,
    AutomationsNew,
    Automation(String),
    AutomationsEmpty,
}

#[derive(Default)]
struct TreeLayout {
    rows: Rc<Vec<Row>>,
    items: Rc<Vec<(RowId, FocusHandle)>>,
    editing: Option<String>,
}

#[derive(Clone)]
pub(super) struct ThreadManagement {
    epoch: u64,
    generation: u64,
    id: String,
    rename: Option<(Entity<TextField>, String)>,
}

#[derive(Clone, Copy)]
pub(super) enum Row {
    /// A project, whether it follows another group, and its thread count when collapsed.
    Project {
        index: usize,
        after: bool,
        folded: Option<usize>,
    },
    Thread(usize),
    /// A project only on other machines: its index there, and the rest as
    /// for a project.
    ElsewhereProject {
        index: usize,
        after: bool,
        folded: Option<usize>,
    },
    /// A thread on another machine, by its index in what they list.
    Elsewhere(usize),
    /// The new-thread draft, at the top of its project's threads.
    Draft,
    AutomationsHeader {
        after: bool,
        folded: Option<usize>,
    },
    AutomationsNew,
    Automation(usize),
    AutomationsEmpty,
}

/// One-line title that gives way to the trailing state.
pub(super) fn title(text: impl Into<SharedString>) -> Div {
    div().flex_1().min_w_0().truncate().child(text.into())
}

/// Draw above later rows without taking space from the sidebar list.
pub(super) fn anchored_row_menu(panel: Div) -> AnyElement {
    deferred(
        anchored()
            .anchor(Anchor::TopRight)
            .snap_to_window_with_margin(px(8.))
            .child(panel),
    )
    .into_any_element()
}

pub(super) fn card_detail_line() -> Div {
    row()
        .pl(px(15.))
        .gap(px(4.))
        .line_height(px(14.))
        .text_size(px(11.))
        .text_color(rgb(colors().subtle))
}

pub(super) fn card_mark(
    state: nav::ThreadRowState,
    color: u32,
    dot_size: Pixels,
    connected: bool,
) -> AnyElement {
    use nav::ThreadRowState::*;
    match state {
        Working if connected => running_mark(px(13.)).into_any_element(),
        Queued(_) | Other => div()
            .size(dot_size)
            .rounded_full()
            .border_1()
            .border_color(rgb(color))
            .into_any_element(),
        Working | Approval | Failed | Interrupted | FinishedUnread => {
            dot(color).size(dot_size).into_any_element()
        }
    }
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Plait {
    pub(super) fn project_collapsed(&self, checkout: &std::path::Path) -> bool {
        self.navigation
            .collapsed
            .contains(&(self.machines.active.clone(), checkout.to_path_buf()))
    }

    pub(super) fn set_project_collapsed(&mut self, checkout: PathBuf, collapsed: bool) {
        let key = (self.machines.active.clone(), checkout);
        if collapsed {
            self.navigation.collapsed.insert(key);
        } else {
            self.navigation.collapsed.remove(&key);
        }
    }

    pub(super) fn active_project(&self) -> &plait_client::model::Project {
        let mut cache = self.navigation.row_cache.borrow_mut();
        let projects = cache.projects.get_or_insert_with(|| {
            self.state
                .projects
                .iter()
                .enumerate()
                .map(|(index, project)| (project.checkout.clone(), index))
                .collect()
        });
        projects
            .get(self.project_of(self.visible_project_checkout()))
            .and_then(|index| self.state.projects.get(*index))
            .or(self.state.projects.first())
            .unwrap_or(&self.no_project)
    }

    /// The project a checkout lists under; a Plait worktree belongs to its repository.
    pub(super) fn project_of<'a>(&'a self, checkout: &'a std::path::Path) -> &'a std::path::Path {
        self.lists().project_of(checkout)
    }

    pub(super) fn thread_index(&self, id: &str) -> Option<usize> {
        let revision = self.host.connection.threads_revision();
        let mut cache = self.navigation.row_cache.borrow_mut();
        if cache.indices_revision != Some(revision) {
            cache.indices = self
                .host
                .connection
                .threads()
                .iter()
                .enumerate()
                .map(|(index, thread)| (thread.id.clone(), index))
                .collect();
            cache.indices_revision = Some(revision);
        }
        cache.indices.get(id).copied()
    }

    pub(super) fn filtered_threads(&self, _: &App) -> Vec<usize> {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().filtered.clone()
    }

    pub(super) fn navigation_rows(&self, _: &App) -> Rc<Vec<Row>> {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().rows.clone()
    }

    pub(super) fn activity(&self) -> nav::MachineActivity {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().activity
    }

    /// How many threads on this machine wait for the person.
    pub(super) fn needs_me(&self) -> usize {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().needs_me
    }

    /// The listed other machines' threads that need the person, by their
    /// index in what those machines list.
    pub(super) fn needs_elsewhere(&self) -> Rc<Vec<usize>> {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().needs_elsewhere.clone()
    }

    /// How many threads wait for the person on the machines the sidebar
    /// lists: the window's own, and every other listed machine's.
    pub(super) fn needs_you(&self) -> usize {
        self.ensure_navigation_rows();
        let cache = self.navigation.row_cache.borrow();
        cache.needs_me + cache.needs_elsewhere.len()
    }

    fn ensure_navigation_rows(&self) {
        let key = RowCacheKey {
            threads_revision: self.host.connection.threads_revision(),
            archived: self.navigation.archived,
            draft: self.draft.open,
            checkout: self.host.creation.checkout.clone(),
            automations_supported: self.automations.supported,
            automations_revision: self.automations.revision,
            automations_collapsed: self.automations.collapsed,
            automations_loading: self.automations.loading,
            links: self.machines.links.revision(),
            all_machines: self.shows_all_machines(),
            thread_models: self.preferences.value.shown().thread_models,
        };
        let mut cache = self.navigation.row_cache.borrow_mut();
        if cache.key.as_ref() == Some(&key) {
            return;
        }
        self.ensure_elsewhere(&mut cache);
        let elsewhere = cache.elsewhere.clone();
        let listing = if key.all_machines {
            plait_client::elsewhere::Listing::All
        } else {
            plait_client::elsewhere::Listing::Window
        };
        cache.needs_elsewhere = Rc::new(elsewhere.needing_you(listing));
        cache.activity =
            nav::machine_activity(self.host.connection.threads(), &self.lists().unread);
        cache.needs_me = nav::needs_me_count(self.host.connection.threads(), &self.lists().unread);
        let mut grouped = HashMap::<&std::path::Path, Vec<usize>>::new();
        for (index, thread) in self.host.connection.threads().iter().enumerate() {
            if !key.archived && thread.archived == Some(true) {
                continue;
            }
            grouped
                .entry(self.project_of(&thread.checkout))
                .or_default()
                .push(index);
        }
        let mut filtered = Vec::new();
        let drafted = key.draft.then(|| self.project_of(&key.checkout));
        let mut rows = Vec::new();
        let mut dividers = HashSet::new();
        for (index, project) in self.state.projects.iter().enumerate() {
            let open = !self.project_collapsed(&project.checkout);
            let there = elsewhere
                .shared
                .get(&project.checkout)
                .map_or_else(Vec::new, |copies| elsewhere.listed_threads(copies, listing));
            let own = grouped
                .remove(project.checkout.as_path())
                .unwrap_or_default();
            let cards = self.project_cards(&own, &there, &elsewhere);
            filtered.extend(
                cards
                    .pins
                    .iter()
                    .chain(&cards.others)
                    .filter_map(|row| match row {
                        Row::Thread(index) => Some(*index),
                        _ => None,
                    }),
            );
            rows.push(Row::Project {
                index,
                after: !rows.is_empty(),
                folded: cards.folded_count(open),
            });
            Self::append_project_cards(
                &mut rows,
                &mut dividers,
                cards,
                open,
                drafted == Some(project.checkout.as_path()),
            );
        }
        for (index, project) in elsewhere.only.iter().enumerate() {
            if !elsewhere.lists_project(Some(&project.copies), false, listing) {
                continue;
            }
            let open = !self.navigation.elsewhere_collapsed.contains(&project.key);
            let there = elsewhere.listed_threads(&project.copies, listing);
            let cards = self.project_cards(&[], &there, &elsewhere);
            rows.push(Row::ElsewhereProject {
                index,
                after: !rows.is_empty(),
                folded: cards.folded_count(open),
            });
            Self::append_project_cards(&mut rows, &mut dividers, cards, open, false);
        }
        cache.dividers = Rc::new(dividers);
        // Automations are the window's machine's own.
        if self.automations.section_visible() {
            let open = !self.automations.collapsed;
            let count = self.automations.items.len();
            rows.push(Row::AutomationsHeader {
                after: !rows.is_empty(),
                folded: (!open && count > 0).then_some(count),
            });
            if open {
                rows.push(Row::AutomationsNew);
                // Only a failure to list reaches here with nothing to list.
                if count == 0 {
                    rows.push(Row::AutomationsEmpty);
                } else {
                    rows.extend((0..count).map(Row::Automation));
                }
            }
        }
        cache.filtered = filtered;
        cache.rows = Rc::new(rows);
        cache.key = Some(key);
        #[cfg(test)]
        {
            cache.recomputations += 1;
        }
    }

    fn project_cards(
        &self,
        own: &[usize],
        there: &[usize],
        elsewhere: &Elsewhere,
    ) -> nav::ProjectCards<Row> {
        let threads = self.host.connection.threads();
        let here = own
            .iter()
            .map(|&i| (Row::Thread(i), &threads[i], &self.lists().unread, 0));
        let remote = there.iter().filter_map(|&i| {
            let (thread, machine) = elsewhere.thread(i)?;
            Some((
                Row::Elsewhere(i),
                &thread.summary,
                &machine.lists.unread,
                thread.machine + 1,
            ))
        });
        nav::project_cards(here.chain(remote))
    }

    fn append_project_cards(
        rows: &mut Vec<Row>,
        dividers: &mut HashSet<usize>,
        cards: nav::ProjectCards<Row>,
        open: bool,
        draft: bool,
    ) {
        let (pins, others) = cards.visible(open);
        rows.extend_from_slice(pins);
        if !pins.is_empty() && (!others.is_empty() || (open && draft)) {
            dividers.insert(rows.len() - 1);
        }
        if open && draft {
            rows.push(Row::Draft);
        }
        rows.extend_from_slice(others);
    }

    /// What the other saved machines add to the list, as the rows last
    /// built from it.
    pub(super) fn elsewhere(&self) -> Rc<Elsewhere> {
        self.ensure_navigation_rows();
        self.navigation.row_cache.borrow().elsewhere.clone()
    }

    /// Matches the other machines' rows to the window's projects again when
    /// either changed. With no other machine listed it does nothing.
    fn ensure_elsewhere(&self, cache: &mut RowCache) {
        let key = (
            self.machines.links.revision(),
            self.host_workspace.revision,
            self.machines.active.clone(),
        );
        if cache.elsewhere_key.as_ref() == Some(&key) {
            return;
        }
        let saved = self.preferences.value.machines.list();
        let others: Vec<_> = saved
            .iter()
            .filter(|machine| machine.id != self.machines.active)
            .filter_map(|machine| self.machines.links.listed(&machine.id, &machine.name))
            .collect();
        if !others.is_empty() || !cache.elsewhere.is_empty() {
            let shown: Vec<&std::path::Path> = self
                .state
                .projects
                .iter()
                .map(|project| project.checkout.as_path())
                .collect();
            let window = plait_client::elsewhere::Window {
                machine: &self.machines.active,
                name: "",
                host: self.host_identity(),
                shown: &shown,
                projects: &self.host_workspace.projects,
            };
            cache.elsewhere = Rc::new(plait_client::elsewhere::elsewhere(window, others));
        }
        cache.elsewhere_key = Some(key);
    }

    fn project_row(
        &self,
        pi: usize,
        after: bool,
        folded: Option<usize>,
        focus: &FocusHandle,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let project = &self.state.projects[pi];
        let checkout = project.checkout.clone();
        let menu_id = format!("project:{}", checkout.display());
        let menu_open = self.navigation.menu.as_ref() == Some(&menu_id);
        let context_id = menu_id.clone();
        let start = checkout.clone();
        let group = SharedString::from(format!("project-row-{pi}"));
        let expanded = !self.project_collapsed(&checkout);
        let unavailable = self.navigation.available.get(&checkout) == Some(&false);
        let found = self.elsewhere();
        let also_on = found
            .shared
            .get(&checkout)
            .map(|copies| found.machine_names(copies));
        let name_tip = also_on
            .as_ref()
            .map(|names| format!("{} · Also on {names}", project.name));
        column()
            .w_full()
            .when(after, |el| el.pt(px(14.)))
            .child(
                row()
                    .group(group.clone())
                    .relative()
                    .capture_any_mouse_down(cx.listener(
                        move |this, event: &MouseDownEvent, window, cx| {
                            if event.button == MouseButton::Right {
                                this.open_row_menu(context_id.clone(), window, cx);
                                window.prevent_default();
                            }
                        },
                    ))
                    .h(px(32.))
                    .gap_0()
                    .child(
                        nav_row(
                            ("project", pi),
                            format!(
                                "{} project, {}{}{}",
                                project.name,
                                checkout.display(),
                                if unavailable {
                                    ", folder unavailable"
                                } else {
                                    ""
                                },
                                also_on
                                    .as_ref()
                                    .map(|names| format!(", also on {names}"))
                                    .unwrap_or_default(),
                            ),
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
                        .when_some(name_tip, |el, tip| {
                            el.tooltip(move |_, cx| cx.new(|_| TextTooltip(tip.clone())).into())
                        })
                        // The chevron stays quiet so the project's name leads the group.
                        .child(
                            icon(if expanded { "down" } else { "right" })
                                .size(px(9.))
                                .text_color(rgb(colors().faint)),
                        )
                        .child(
                            title(project.name.clone())
                                .text_size(px(13.5))
                                .text_color(rgb(colors().strong))
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .when(unavailable, |el| {
                            el.child(tag("project-missing", "Missing", colors().amber))
                        })
                        .when_some(folded, |el, count| {
                            el.child(
                                tag("project-folded-count", count.to_string(), colors().subtle)
                                    .flex_shrink_0(),
                            )
                        })
                        .on_activate(cx, move |this, _, cx| {
                            let collapsed = this.project_collapsed(&checkout);
                            this.set_project_collapsed(checkout.clone(), !collapsed);
                            this.navigation.invalidate_rows();
                            cx.notify();
                        }),
                    )
                    // Out of the way until the row is hovered or the button has focus.
                    .child(
                        icon_button(
                            ("project-new-thread", pi),
                            "plus",
                            format!("New thread in {}", project.name),
                        )
                        .size(px(22.))
                        .opacity(if focused { 1. } else { 0. })
                        .group_hover(group.clone(), |s| s.opacity(1.))
                        .focus_visible(|s| s.border_color(rgb(colors().blue)).opacity(1.))
                        .tooltip(|_, cx| cx.new(|_| TextTooltip("New thread here".into())).into())
                        .on_activate(cx, move |this, window, cx| {
                            this.close_overview(window, cx);
                            this.open_draft_in(start.clone(), window, cx)
                        }),
                    )
                    .child(
                        icon_button(
                            ("project-actions", pi),
                            "more",
                            format!("Actions for {} project", project.name),
                        )
                        .size(px(22.))
                        .opacity(if focused || menu_open { 1. } else { 0. })
                        .group_hover(group, |s| s.opacity(1.))
                        .focus_visible(|s| s.border_color(rgb(colors().blue)).opacity(1.))
                        .on_activate(cx, move |this, window, cx| {
                            this.open_row_menu(menu_id.clone(), window, cx);
                            cx.stop_propagation();
                        }),
                    )
                    .when(menu_open, |row| {
                        row.child(
                            div()
                                .absolute()
                                .top(px(32.))
                                .right_0()
                                .child(self.project_menu(pi, also_on.as_deref(), cx)),
                        )
                    }),
            )
            .into_any_element()
    }

    fn thread_card_entity(
        &mut self,
        index: usize,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let revision = self.host.connection.threads_revision();
        let threads = self.host.connection.threads();
        if self.navigation.cached_rows_revision != Some(revision) {
            let ids: HashSet<_> = threads.iter().map(|thread| thread.id.as_str()).collect();
            self.navigation
                .cached_rows
                .retain(|id, _| ids.contains(id.as_str()));
            self.navigation.cached_rows_revision = Some(revision);
        }
        let thread = &threads[index];
        let flags = ThreadRowFlags {
            checkout: thread.checkout.clone(),
            unread: self.lists().unread.contains(&thread.id),
            worktree: self.lists().worktree(&thread.checkout).is_some(),
        };
        let id = thread.id.clone();
        let (old, view) = self
            .navigation
            .cached_rows
            .entry(id.clone())
            .or_insert_with(|| {
                let owner = cx.weak_entity();
                let focus = focus.clone();
                let view = cx.new(|_| ThreadCard {
                    owner,
                    id: id.into(),
                    focus,
                    title: None,
                    counts: None,
                    label: None,
                });
                (flags.clone(), view)
            });
        *old = flags;
        let counts = thread.agents.map(|c| (c.running, c.commands));
        if view.read(cx).focus != *focus || view.read(cx).counts != counts {
            view.update(cx, |card, _| {
                card.focus = focus.clone();
                if card.counts != counts {
                    card.counts = counts;
                    card.label = thread
                        .agents
                        .as_ref()
                        .and_then(plait_client::agents::card_count)
                        .map(CountLabel::new);
                }
            });
        }
        // Keep the entity's accessibility IDs through reorder and scrolling.
        // The view itself must render every frame to contribute its nodes.
        view.clone().into_any_element()
    }

    #[cfg(test)]
    pub(super) fn cached_card_title(&self, thread: &str, cx: &App) -> EntityId {
        self.navigation.cached_rows[thread]
            .1
            .read(cx)
            .title
            .as_ref()
            .unwrap()
            .entity_id()
    }

    fn thread_card(&self, view: &mut ThreadCard, cx: &mut Context<Self>) -> AnyElement {
        let id = view.id.as_ref();
        let focus = &view.focus;
        let Some(index) = self.thread_index(id) else {
            return div().into_any_element();
        };
        let thread = &self.host.connection.threads()[index];
        let selected = self.host.thread.selected.as_deref() == Some(id);
        if let Some((editing, field)) = &self.navigation.rename
            && editing == id
        {
            return row()
                .id("rename-card")
                .track_focus(focus)
                .w_full()
                .h(px(ROW_HEIGHT + 2.))
                .gap_1()
                .pl_2()
                .children(self.thread_machine_glyph(&self.machines.active))
                .child(div().flex_1().min_w_0().child(field.clone()))
                .child(
                    icon_button("rename-save", "right", "Save thread name")
                        .on_activate(cx, |this, window, cx| this.finish_rename(window, cx)),
                )
                .child(
                    icon_button("rename-cancel", "close", "Cancel rename").on_activate(
                        cx,
                        |this, window, cx| {
                            this.navigation.rename = None;
                            window.focus(&this.focus, cx);
                            cx.notify();
                        },
                    ),
                )
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if this
                        .navigation
                        .rename
                        .as_ref()
                        .is_some_and(|(_, field)| field.read(cx).is_composing())
                    {
                        return;
                    }
                    if event.keystroke.key == "enter" {
                        this.finish_rename(window, cx);
                        cx.stop_propagation();
                    } else if event.keystroke.key == "escape" {
                        this.navigation.rename = None;
                        window.focus(&this.focus, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .into_any_element();
        }
        let menu_id = view.id.clone();
        let context_id = menu_id.clone();
        let id = menu_id.clone();
        let popover_id = menu_id.clone();
        let menu_open = self.navigation.menu.as_deref() == Some(menu_id.as_ref());
        let confirming = self.navigation.confirm_archive.as_deref() == Some(menu_id.as_ref());
        let card = nav::Card::new(
            thread,
            self.lists(),
            self.summary_title(thread),
            self.card_model_name(thread),
            now_ms(),
        );
        let has_agents = thread.agents.is_some();
        let open_agents = has_agents && self.card_is_open(&id);
        let count = view.label.as_ref().filter(|_| card.word.is_none());
        let palette = colors();
        use nav::ThreadRowState::*;
        let state_color = thread_row_colors(card.state, selected).0;
        let emphasis = !matches!(card.state, Queued(_) | Other);
        let actions = self.host.protocol() >= 3;
        let thread_models = self.preferences.value.shown().thread_models;
        let queue = thread.checkout_queue.as_ref().map(|queue| queue.detail());
        // With the second line hidden, hover says what it would have said.
        let hidden = card.details.as_ref().filter(|_| !thread_models);
        let tooltip = card_hint(
            &card.title,
            queue,
            hidden.and_then(|d| d.model.as_deref()),
            hidden
                .and_then(|d| d.harness)
                .map(|harness| harness.label()),
            hidden.and_then(|d| d.age.as_deref()),
        );
        let name = format!(
            "Thread {id} · {}. {}{}{}",
            card.spoken_state,
            card.title,
            if card.branch.is_some() {
                ". In its own worktree"
            } else {
                ""
            },
            if card.unread { ". Unread activity" } else { "" },
        );
        let name = if thread.pinned {
            format!("{name}, pinned")
        } else {
            name
        };
        let mut name = match card.details.as_ref().and_then(|d| d.model.as_ref()) {
            Some(model) => format!("{name}. Model {model}"),
            None => name,
        };
        if let Some(count) = &view.label {
            name.push_str(". ");
            name.push_str(&count.text);
        } else if has_agents {
            name.push_str(". Agents");
        }
        let title_data = CardTitle {
            interface_font: self.preferences.value.interface_font,
            text: card.title,
            state: card.state,
            connected: self.host.connection.connected,
            reduced_motion: cx.reduce_motion(),
            mark_color: state_color,
            text_color: if emphasis {
                palette.strong
            } else {
                palette.muted
            },
        };
        let title_view = match &view.title {
            Some(title) if *title.read(cx) == title_data => title.clone(),
            _ => view.title.insert(cx.new(|_| title_data)).clone(),
        };
        column()
            .w_full()
            .pb(px(2.))
            .relative()
            .group("thread-card")
            .capture_any_mouse_down(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if event.button == MouseButton::Right && this.host.protocol() >= 3 {
                        this.open_row_menu(context_id.to_string(), window, cx);
                        window.prevent_default();
                    }
                }),
            )
            .child(
                nav_row("host-thread", name, selected)
                    .role(Role::TreeItem)
                    .aria_level(2)
                    .aria_selected(selected)
                    .when(has_agents, |el| el.aria_expanded(open_agents))
                    .track_focus(focus)
                    .h_auto()
                    .flex_col()
                    .items_stretch()
                    // Include the one-point outline in the specified padding.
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
                            .when(actions, |el| el.pr(px(19.)))
                            .children(self.thread_machine_glyph(&self.machines.active))
                            .child(
                                title_view.cached(
                                    StyleRefinement::default()
                                        .flex_1()
                                        .min_w(px(13.))
                                        .h(px(16.)),
                                ),
                            )
                            .when(card.archived, |el| {
                                el.child(
                                    tag("thread-archived", "Archived", palette.subtle)
                                        .flex_shrink_0(),
                                )
                            })
                            .when(
                                thread.pinned && (!thread_models || card.details.is_none()),
                                |el| el.child(pin_icon()),
                            )
                            .when_some(count, |el, count| {
                                let count_id = id.clone();
                                el.child(
                                    button("agent-count", count.text.clone())
                                        .font_features(tabular_nums())
                                        .aria_label(if open_agents {
                                            count.hide.clone()
                                        } else {
                                            count.show.clone()
                                        })
                                        .aria_expanded(open_agents)
                                        .h(px(16.))
                                        .font_weight(FontWeight::NORMAL)
                                        .px_1()
                                        .text_size(px(11.))
                                        .text_color(rgb(hint_on(if selected {
                                            palette.selected
                                        } else {
                                            palette.rail
                                        })))
                                        .on_activate(cx, move |this, _, cx| {
                                            cx.stop_propagation();
                                            this.set_agent_card(&count_id, !open_agents, cx);
                                        }),
                                )
                            })
                            .when_some(card.word, |el, word| {
                                el.child(
                                    tag("thread-status", word, state_color)
                                        .font_weight(FontWeight::MEDIUM)
                                        .flex_shrink_0(),
                                )
                            }),
                    )
                    .when_some(card.branch, |el, branch| {
                        el.child(
                            card_detail_line()
                                .font_family(mono())
                                .child(icon("branch").size(px(11.)).text_color(rgb(palette.subtle)))
                                .child(title(branch.to_owned())),
                        )
                    })
                    .when_some(card.details.filter(|_| thread_models), |el, details| {
                        el.child(
                            card_detail_line()
                                .when_some(details.harness, |el, harness| {
                                    if let Some(logo) = harness_logo(harness) {
                                        el.child(logo.size(px(11.)).text_color(rgb(palette.subtle)))
                                    } else {
                                        el.child(div().child(harness.label()))
                                    }
                                })
                                .when(details.model.is_none(), |el| el.child(div().flex_1()))
                                .when_some(details.model, |el, model| {
                                    el.child(title(model.into_owned()))
                                })
                                .when(thread.pinned, |el| el.child(pin_icon()))
                                .when_some(details.age.filter(|_| !thread.pinned), |el, age| {
                                    el.child(div().flex_shrink_0().font_family(mono()).child(age))
                                }),
                        )
                    })
                    .when(open_agents, |el| {
                        el.children(self.card_agent_lines(thread, cx))
                    })
                    .when(has_agents, |el| {
                        let arrow_id = id.clone();
                        let focus = focus.clone();
                        el.on_key_down(cx.listener(
                            move |this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.modifiers != Modifiers::default() {
                                    return;
                                }
                                let open = match event.keystroke.key.as_str() {
                                    "right" => true,
                                    "left" => false,
                                    _ => return,
                                };
                                if !open {
                                    window.focus(&focus, cx);
                                }
                                this.set_agent_card(&arrow_id, open, cx);
                                cx.stop_propagation();
                            },
                        ))
                    })
                    .on_activate(cx, move |this, window, cx| {
                        this.close_overview(window, cx);
                        this.select_host_thread(id.to_string(), window, cx)
                    }),
            )
            .when(actions, |el| {
                el.child(
                    icon_button(
                        "thread-actions",
                        "more",
                        format!("Actions for {}", self.thread_name(&menu_id)),
                    )
                    .absolute()
                    .top(px(5.))
                    .right(px(4.))
                    .size(px(20.))
                    .opacity(if menu_open { 1. } else { 0. })
                    .group_hover("thread-card", |s| s.opacity(1.))
                    .focus_visible(|s| focused_control(s).opacity(1.))
                    .on_activate(cx, move |this, window, cx| {
                        this.open_row_menu(menu_id.to_string(), window, cx);
                        cx.stop_propagation();
                    }),
                )
            })
            // Zero-width anchors at the button's edge: the popover opens under the
            // button, right edges aligned, and moves if the window has no room.
            .when(menu_open, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(27.))
                        .right(px(4.))
                        .child(self.thread_menu(&popover_id, cx)),
                )
            })
            .when(confirming, |el| {
                el.child(
                    div()
                        .absolute()
                        .top(px(27.))
                        .right(px(4.))
                        .child(self.archive_card(cx)),
                )
            })
            .into_any_element()
    }

    pub(super) fn card_model_name(&self, thread: &ThreadSummary) -> Option<&str> {
        // A card can belong to a different harness from the selected thread.
        thread
            .harness
            .and_then(|harness| self.harness_model(harness, &thread.model))
            .or_else(|| {
                self.host
                    .connection
                    .status
                    .as_ref()?
                    .models
                    .iter()
                    .find(|model| {
                        model.provider == thread.model.provider
                            && model.model_id == thread.model.model_id
                    })
            })
            .map(|model| model.name.as_str())
    }

    fn tree_items(&self, rows: &Rc<Vec<Row>>, cx: &App) -> Rc<Vec<(RowId, FocusHandle)>> {
        let scroll = &self.navigation.scroll;
        let elsewhere = self.elsewhere();
        let mut layout = self.navigation.layout.borrow_mut();
        if !Rc::ptr_eq(&layout.rows, rows) {
            let top = scroll.logical_scroll_top();
            let anchor = layout.items.get(top.item_ix).map(|(id, _)| id);
            let handles: HashMap<_, _> =
                layout.items.iter().map(|(id, focus)| (id, focus)).collect();
            let items: Vec<_> = rows
                .iter()
                .map(|row| {
                    let id = match *row {
                        Row::Project { index, .. } => {
                            RowId::Project(self.state.projects[index].checkout.clone())
                        }
                        Row::Thread(index) => {
                            RowId::Thread(self.host.connection.threads()[index].id.clone())
                        }
                        Row::ElsewhereProject { index, .. } => {
                            RowId::ElsewhereProject(elsewhere.only[index].key.clone())
                        }
                        Row::Elsewhere(index) => match elsewhere.thread(index) {
                            Some((thread, machine)) => {
                                RowId::Elsewhere(machine.id.clone(), thread.summary.id.clone())
                            }
                            None => RowId::Elsewhere(Default::default(), String::new()),
                        },
                        Row::Draft => RowId::Draft,
                        Row::AutomationsHeader { .. } => RowId::AutomationsHeader,
                        Row::AutomationsNew => RowId::AutomationsNew,
                        Row::Automation(index) => {
                            RowId::Automation(self.automations.items[index].summary.id.clone())
                        }
                        Row::AutomationsEmpty => RowId::AutomationsEmpty,
                    };
                    let focus = handles.get(&id).map_or_else(
                        || cx.focus_handle().tab_stop(true),
                        |focus| (*focus).clone(),
                    );
                    (id, focus)
                })
                .collect();
            if items
                .iter()
                .map(|(id, _)| id)
                .eq(layout.items.iter().map(|(id, _)| id))
            {
                scroll.remeasure();
            } else {
                scroll.splice_focusable(
                    0..scroll.item_count(),
                    items.iter().map(|(_, handle)| Some(handle.clone())),
                );
                if top != ListOffset::default() && !items.is_empty() {
                    let index =
                        anchor.and_then(|anchor| items.iter().position(|(id, _)| id == anchor));
                    scroll.scroll_to(index.map_or(
                        ListOffset {
                            item_ix: top.item_ix.min(items.len() - 1),
                            offset_in_item: px(0.),
                        },
                        |item_ix| ListOffset { item_ix, ..top },
                    ));
                }
            }
            layout.rows = rows.clone();
            layout.items = Rc::new(items);
        }
        let editing = self.navigation.rename.as_ref().map(|(id, _)| id);
        if editing != layout.editing.as_ref() {
            for (index, (id, _)) in layout.items.iter().enumerate() {
                if let RowId::Thread(id) = id
                    && (Some(id) == editing || Some(id) == layout.editing.as_ref())
                {
                    scroll.remeasure_items(index..index + 1);
                }
            }
            layout.editing = editing.cloned();
        }
        layout.items.clone()
    }

    pub(super) fn remeasure_agent_card(&self, id: &str) {
        if let Some(i) = self
            .navigation
            .layout
            .borrow()
            .items
            .iter()
            .position(|(item, _)| matches!(item,RowId::Thread(key) if key == id))
        {
            self.navigation.scroll.remeasure_items(i..i + 1);
        }
    }

    fn reveal_tree_item(&self, index: usize) {
        let scroll = &self.navigation.scroll;
        if scroll.bounds_for_item(index).is_some() {
            scroll.scroll_to_reveal_item(index);
        } else {
            // A distant card may have no measured position yet.
            scroll.scroll_to(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
        }
    }

    fn tree(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.navigation_rows(cx);
        let items = self.tree_items(&rows, cx);
        let empty = rows.is_empty();
        let keyboard = items.clone();
        let dividers = self.navigation.row_cache.borrow().dividers.clone();
        column()
            .id("project-tree")
            .role(Role::Tree)
            .aria_label("Projects and threads")
            .audited()
            .flex_1()
            .min_h_0()
            .px_2()
            .py_2()
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let step = match event.keystroke.key.as_str() {
                    "up" => -1,
                    "down" => 1,
                    _ => return,
                };
                if event.keystroke.modifiers != Modifiers::default() {
                    return;
                }
                if let Some(index) = keyboard
                    .iter()
                    .position(|(_, focus)| focus.is_focused(window))
                {
                    cx.stop_propagation();
                    if let Some(next) = index.checked_add_signed(step)
                        && let Some((_, focus)) = keyboard.get(next)
                    {
                        this.reveal_tree_item(next);
                        window.focus(focus, cx);
                        cx.notify();
                    }
                }
            }))
            .when(empty, |el| {
                el.child(tag("navigation-empty", "No matching threads.", colors().muted).p_2())
            })
            .when(!empty, |el| {
                el.child(
                    list(
                        self.navigation.scroll.clone(),
                        cx.processor(move |this, position, window, cx| {
                            let (_, focus) = &items[position];
                            let item = match rows[position] {
                                Row::Project {
                                    index,
                                    after,
                                    folded,
                                } => this.project_row(
                                    index,
                                    after,
                                    folded,
                                    focus,
                                    focus.is_focused(window),
                                    cx,
                                ),
                                Row::Thread(index) => this.thread_card_entity(index, focus, cx),
                                Row::ElsewhereProject {
                                    index,
                                    after,
                                    folded,
                                } => this.elsewhere_project_row(index, after, folded, focus, cx),
                                Row::Elsewhere(index) => this.elsewhere_card(index, focus, cx),
                                Row::Draft => this.draft_row(focus, cx),
                                Row::AutomationsHeader { after, folded } => this
                                    .automations_header_row(
                                        after,
                                        folded,
                                        focus,
                                        focus.is_focused(window),
                                        cx,
                                    ),
                                Row::AutomationsNew => this.automations_new_row(focus, cx),
                                Row::Automation(index) => this.automation_card(index, focus, cx),
                                Row::AutomationsEmpty => this.automations_empty_row(focus),
                            };
                            if dividers.contains(&position) {
                                column()
                                    .w_full()
                                    .child(item)
                                    .child(div().h(px(1.)).bg(rgb(colors().border)))
                                    .into_any_element()
                            } else {
                                item
                            }
                        }),
                    )
                    .size_full(),
                )
            })
    }

    /// Reads the thread list and folder state again, for threads older than
    /// the host streams and folders that came back.
    pub(super) fn refresh_thread_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigation.available.clear();
        self.load_threads(window, cx);
    }

    /// Lists every hidden project of the selected machine again.
    pub(super) fn show_hidden_projects(&mut self, cx: &mut Context<Self>) {
        // Only the hidden flags change: opening a project asks the host to
        // check its folder, and one missing folder would stop the rest.
        self.update_lists(|lists| lists.hidden.clear(), cx);
        self.rebuild_projects(cx);
    }

    /// Notices about the list itself. Its tools are menu and palette actions.
    fn navigation_controls(&self) -> impl IntoElement {
        column()
            .px_2()
            .pt_2()
            .gap_2()
            .when(self.navigation.managing.is_some(), |el| {
                el.child(tag("navigation-saving", "Saving thread…", colors().subtle))
            })
            .when(self.navigation.loading, |el| {
                el.child(tag(
                    "navigation-loading",
                    "Loading threads…",
                    colors().subtle,
                ))
            })
            .when(self.host.connection.threads().len() > 200, |el| {
                el.child(tag(
                    "navigation-limit",
                    "Newest 200 live · Refresh older threads",
                    colors().subtle,
                ))
            })
            .when_some(self.navigation.error.clone(), |el, error| {
                el.child(
                    tag("navigation-error-text", error, colors().amber)
                        .id("navigation-error")
                        .role(Role::Alert)
                        .audited()
                        .line_height(px(16.)),
                )
            })
    }

    fn project_menu(
        &self,
        index: usize,
        also_on: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let project = &self.state.projects[index];
        let checkout = &project.checkout;
        let action =
            |control: Control, open: fn(&mut Self, PathBuf, &mut Window, &mut Context<Self>)| {
                let path = checkout.clone();
                control.on_activate(cx, move |this, window, cx| {
                    this.dismiss_row_menu(window, cx);
                    open(this, path.clone(), window, cx);
                })
            };
        let first = button("project-open", "Open project")
            .when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                el.track_focus(focus)
            });
        let owner = format!("project:{}", checkout.display());
        let panel = self
            .row_menu_panel(owner, false, cx)
            .child(
                tag(
                    "project-menu-heading",
                    project.name.clone(),
                    colors().strong,
                )
                .truncate(),
            )
            .when_some(also_on, |el, names| {
                el.child(tag(
                    "project-menu-also-on",
                    format!("Also on {names}"),
                    colors().subtle,
                ))
            })
            .child(action(first, Self::change_checkout))
            .child(action(
                button("project-worktrees", "Worktrees"),
                Self::open_worktrees,
            ))
            .child(action(
                button("project-issues", "Linear issues"),
                Self::open_issues,
            ))
            .when(self.graph_supported(), |el| {
                el.child(action(button("project-graph", "Graph"), Self::open_graph))
            })
            .child(action(
                button("project-settings", "Project settings…"),
                Self::show_settings_for_project,
            ))
            .child(action(
                button("project-hide", "Remove from sidebar"),
                Self::hide_project_from_sidebar,
            ))
            .child(tag(
                "project-menu-note",
                "Removing a project keeps its host threads.",
                colors().subtle,
            ));
        anchored_row_menu(panel)
    }

    fn hide_project_from_sidebar(
        &mut self,
        checkout: PathBuf,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project_of(&self.host.creation.checkout) == checkout {
            self.navigation.error = Some(
                "Open another project before removing this one. Host threads are kept.".into(),
            );
        } else {
            self.update_lists(|lists| lists.hide(&checkout), cx);
            self.rebuild_projects(cx);
        }
        cx.notify();
    }

    /// Show a thread's card: open the sidebar, unfold its project, include
    /// archived threads if it is one, and scroll it into view.
    fn reveal_thread(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sidebar {
            self.toggle_sidebar(window, cx);
        }
        if let Some((project, archived)) = self
            .host
            .connection
            .threads()
            .iter()
            .find(|thread| thread.id == id)
            .map(|thread| {
                (
                    self.project_of(&thread.checkout).to_path_buf(),
                    thread.archived == Some(true),
                )
            })
        {
            self.set_project_collapsed(project, false);
            if archived {
                self.navigation.archived = true;
            }
        }
        self.navigation.invalidate_rows();
        let rows = self.navigation_rows(cx);
        let items = self.tree_items(&rows, cx);
        if let Some(index) = items
            .iter()
            .position(|(item, _)| matches!(item, RowId::Thread(thread) if thread == id))
        {
            self.reveal_tree_item(index);
        }
    }

    /// A thread's actions, drawn over the sidebar from where this is placed.
    /// `deferred` paints it above the cards after it; `anchored` keeps it on
    /// screen. Escape and an outside click close it here.
    fn thread_menu(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(thread) = self
            .host
            .connection
            .threads()
            .iter()
            .find(|thread| thread.id == id)
        else {
            return div().into_any_element();
        };
        let owner = id.to_owned();
        let rename = id.to_owned();
        let archive = id.to_owned();
        let pin = id.to_owned();
        let project = plait_client::state::project_name(self.project_of(&thread.checkout));
        let pin_label = if thread.pinned {
            "Unpin".to_owned()
        } else {
            format!("Pin to {project}")
        };
        let make_automation = id.to_owned();
        let can_make_automation =
            self.automations.supported && self.automations.by_thread(id).is_none();
        let archived = thread.archived == Some(true);
        let worktrees = thread.checkout.clone();
        let branch = self
            .lists()
            .worktree(&thread.checkout)
            .map(|tree| tree.branch.clone());
        let remove = thread.checkout.clone();
        let open_thread = self.host.thread.selected.as_deref() == Some(id);
        // A button with its shortcut at the right edge, when it has one.
        let keyed = |button: Control, action: &str, hint_id: &'static str| {
            let keys = self.shortcut_label(action);
            div()
                .relative()
                .child(button)
                .when(open_thread && !keys.is_empty(), |el| {
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .right_2()
                            .h(px(ROW_HEIGHT))
                            .flex()
                            .items_center()
                            .child(tag(hint_id, keys, colors().subtle)),
                    )
                })
        };
        let panel = self
            .row_menu_panel(owner, open_thread, cx)
            .child(tag("thread-menu-title", self.thread_title(id), colors().strong).truncate())
            .child(keyed(
                button("thread-rename", "Rename thread…")
                    .when_some(self.navigation.menu_focus.as_ref(), |el, focus| {
                        el.track_focus(focus)
                    })
                    .on_activate(cx, move |this, window, cx| {
                        this.begin_rename(rename.clone(), window, cx)
                    }),
                "thread.rename",
                "thread-rename-keys",
            ))
            .when(!archived, |el| {
                let supported = self.host.connection.has_thread_pins;
                el.child(keyed(
                    button("thread-pin", pin_label)
                        .disabled(!supported)
                        .when(!supported, |el| {
                            el.tooltip(|_, cx| {
                                cx.new(|_| TextTooltip("Update the host to pin threads.".into()))
                                    .into()
                            })
                        })
                        .on_activate(cx, move |this, window, cx| {
                            this.toggle_thread_pin(&pin, window, cx)
                        }),
                    "thread.pin",
                    "thread-pin-keys",
                ))
            })
            .child(keyed(
                button(
                    "thread-archive",
                    if archived {
                        "Unarchive thread"
                    } else {
                        "Archive thread"
                    },
                )
                .on_activate(cx, move |this, window, cx| {
                    this.archive_thread(archive.clone(), !archived, window, cx)
                }),
                "thread.archive",
                "thread-archive-keys",
            ))
            .when(can_make_automation, |el| {
                el.child(
                    button("thread-make-automation", "Make automation from this thread")
                        .on_activate(cx, move |this, window, cx| {
                            this.open_automation_form_from_thread(
                                make_automation.clone(),
                                window,
                                cx,
                            );
                        }),
                )
            })
            .when_some(branch, |el, branch| {
                el.child(
                    tag(
                        "thread-menu-worktree",
                        format!("Worktree on {branch}"),
                        colors().subtle,
                    )
                    .truncate(),
                )
                .child(
                    button("thread-worktrees", "Worktrees")
                        .on_activate(cx, move |this, window, cx| {
                            this.open_worktrees(worktrees.clone(), window, cx)
                        }),
                )
                .child(
                    button("thread-remove-worktree", "Remove worktree…")
                        .disabled(self.worktree_busy)
                        .on_activate(cx, move |this, window, cx| {
                            this.remove_worktree(remove.clone(), window, cx)
                        }),
                )
            });
        anchored_row_menu(panel)
    }

    /// A menu for a different row must not rename or archive the selected thread.
    pub(super) fn row_menu_panel(
        &self,
        owner: String,
        allow_thread_shortcuts: bool,
        cx: &Context<Self>,
    ) -> Div {
        column()
            .w(px(240.))
            .p_2()
            .gap_2()
            .border_1()
            .border_color(rgb(colors().edge))
            .rounded(px(SURFACE_CORNER))
            .shadow(floating_shadow())
            .bg(rgb(colors().raised))
            .occlude()
            .when_some(self.navigation.menu_panel.as_ref(), |el, focus| {
                el.track_focus(focus)
            })
            .when(!allow_thread_shortcuts, |el| {
                el.on_action(|_: &super::RenameThread, _, cx| cx.stop_propagation())
                    .on_action(|_: &super::PinThread, _, cx| cx.stop_propagation())
                    .on_action(|_: &super::ArchiveThread, _, cx| cx.stop_propagation())
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.dismiss_row_menu(window, cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                if this.navigation.menu.as_ref() == Some(&owner) {
                    this.navigation.menu = None;
                    this.navigation.menu_return = None;
                    cx.notify();
                }
            }))
    }

    /// Switching between popovers keeps the return target from before the first one.
    fn save_popover_return_focus(&mut self, window: &Window, cx: &Context<Self>) {
        let inside_popover = [
            self.navigation.menu_panel.as_ref(),
            self.navigation.archive_focus.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|panel| panel.contains_focused(window, cx));
        if !inside_popover {
            self.navigation.menu_return = window.focused(cx);
        }
    }

    pub(super) fn open_row_menu(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_popover_return_focus(window, cx);
        // The first button tracks this handle, so it must keep its tab stop.
        let focus = self
            .navigation
            .menu_focus
            .get_or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let panel = self
            .navigation
            .menu_panel
            .get_or_insert_with(|| cx.focus_handle());
        self.navigation.confirm_archive = None;
        let owner = id.clone();
        self.navigation.popover_blur =
            Some(cx.on_focus_out(panel, window, move |this, _, _, cx| {
                if this.navigation.menu.as_ref() == Some(&owner) {
                    this.navigation.menu = None;
                    this.navigation.menu_return = None;
                    cx.notify();
                }
            }));
        self.navigation.menu = Some(id);
        window.focus(&focus, cx);
        cx.notify();
    }

    /// Escape in a row menu: close it and give focus back.
    pub(super) fn dismiss_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigation.menu = None;
        let focus = self
            .navigation
            .menu_return
            .take()
            .unwrap_or_else(|| self.focus.clone());
        window.focus(&focus, cx);
        cx.notify();
    }

    /// The archive shortcut: archive at once when asking is off or this is an
    /// unarchive, else ask in a card under the thread's card.
    pub(super) fn request_archive(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A row being renamed has no room for the card, and the field keeps focus.
        if self.navigation.rename.is_some() {
            return;
        }
        let Some(archived) = self
            .host
            .connection
            .threads()
            .iter()
            .find(|thread| thread.id == id)
            .map(|thread| thread.archived == Some(true))
        else {
            return;
        };
        if !needs_archive_question(archived, self.preferences.value.skip_archive_confirmation) {
            self.archive_thread(id, !archived, window, cx);
            return;
        }
        if self.host.protocol() < 3 || !self.host.connection.connected {
            return;
        }
        self.save_popover_return_focus(window, cx);
        self.reveal_thread(&id, window, cx);
        self.navigation.menu = None;
        self.navigation.confirm_archive = Some(id);
        self.navigation.remember_archive = false;
        let focus = self
            .navigation
            .archive_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        self.navigation.popover_blur = Some(cx.on_focus_out(&focus, window, |this, _, _, cx| {
            if this.navigation.confirm_archive.take().is_some() {
                cx.notify();
            }
        }));
        window.focus(&focus, cx);
        cx.notify();
    }

    pub(super) fn cancel_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.navigation.confirm_archive.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Archive the thread the card asks about; a ticked box saves the choice.
    pub(super) fn confirm_archive_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.navigation.confirm_archive.take() else {
            return;
        };
        if self.navigation.remember_archive {
            let mut value = self.preferences.value.clone();
            value.skip_archive_confirmation = true;
            self.set_preferences(value, super::jump::PreferenceGroup::Keyboard, cx);
        }
        window.focus(&self.focus, cx);
        self.archive_thread(id, true, window, cx);
        cx.notify();
    }

    /// "Archive this thread?", drawn from where it is placed like `thread_menu`.
    /// Return archives, Escape or a click outside cancels.
    fn archive_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let remember = self.navigation.remember_archive;
        let panel = column()
            .w(px(240.))
            .p_2()
            .gap_2()
            .border_1()
            .border_color(rgb(colors().edge))
            .rounded(px(SURFACE_CORNER))
            .shadow(floating_shadow())
            .bg(rgb(colors().raised))
            .occlude()
            .when_some(self.navigation.archive_focus.as_ref(), |el, focus| {
                el.track_focus(focus)
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    // Return on a focused button inside the card is that button's.
                    "enter"
                        if this
                            .navigation
                            .archive_focus
                            .as_ref()
                            .is_some_and(|focus| focus.is_focused(window)) =>
                    {
                        this.confirm_archive_now(window, cx)
                    }
                    "escape" => this.cancel_archive(window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.cancel_archive(window, cx)))
            .child(tag(
                "archive-card-title",
                "Archive this thread?",
                colors().strong,
            ))
            .child(
                button(
                    "archive-remember",
                    if remember {
                        "☑  Remember this setting"
                    } else {
                        "☐  Remember this setting"
                    },
                )
                .role(Role::CheckBox)
                .aria_toggled(if remember {
                    Toggled::True
                } else {
                    Toggled::False
                })
                .on_activate(cx, |this, _, cx| {
                    this.navigation.remember_archive = !this.navigation.remember_archive;
                    cx.notify();
                }),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        button("archive-cancel", "Cancel")
                            .on_activate(cx, |this, window, cx| this.cancel_archive(window, cx)),
                    )
                    .child(
                        toned_button("archive-confirm", "Archive", Tone::Primary)
                            .on_activate(cx, |this, window, cx| {
                                this.confirm_archive_now(window, cx)
                            }),
                    ),
            );
        deferred(
            anchored()
                .anchor(Anchor::TopRight)
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        )
        .into_any_element()
    }

    pub(super) fn begin_rename(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.host.protocol() < 3 || !self.host.connection.connected {
            return;
        }
        self.reveal_thread(&id, window, cx);
        self.navigation.confirm_archive = None;
        let title = self.rename_text(&id);
        let field = cx.new(|cx| {
            let mut field = TextField::new("Thread name", "Name this thread", cx);
            field.set_text(&title, cx);
            field
        });
        window.focus(&field.focus_handle(cx), cx);
        self.navigation.rename = Some((id, field));
        self.navigation.menu = None;
        self.navigation.error = None;
        cx.notify();
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, field)) = &self.navigation.rename else {
            return;
        };
        let name = field.read(cx).text().trim().to_owned();
        if name.is_empty() || name.chars().count() > 200 {
            self.navigation.error = Some("Use a name between 1 and 200 characters.".into());
            cx.notify();
            return;
        }
        let id = id.clone();
        self.manage_thread(id.clone(), Request::rename_thread(id, name), window, cx);
    }

    pub(super) fn toggle_thread_pin(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.host.connection.has_thread_pins {
            return;
        }
        let Some(index) = self.thread_index(id) else {
            return;
        };
        let thread = &self.host.connection.threads()[index];
        if thread.archived == Some(true) {
            return;
        }
        self.manage_thread(
            id.to_owned(),
            Request::PinThread {
                thread_id: id.to_owned(),
                pinned: !thread.pinned,
            },
            window,
            cx,
        );
    }

    pub(super) fn archive_thread(
        &mut self,
        id: String,
        archived: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.manage_thread(
            id.clone(),
            Request::archive_thread(id, archived),
            window,
            cx,
        );
    }

    fn manage_thread(
        &mut self,
        id: String,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(operation) = self.begin_thread_management(id, &request, cx) else {
            return;
        };
        self.host_request::<ThreadReply>(request, window, cx, move |this, reply, window, cx| {
            this.finish_thread_management(operation, reply, window, cx);
        });
    }

    pub(super) fn begin_thread_management(
        &mut self,
        id: String,
        request: &Request,
        cx: &App,
    ) -> Option<ThreadManagement> {
        if self.navigation.managing.is_some()
            || !self.host.connection.connected
            || self.host.protocol() < 3
        {
            return None;
        }
        self.navigation.management_generation += 1;
        let operation = ThreadManagement {
            epoch: self.host.connection.epoch,
            generation: self.navigation.management_generation,
            rename: self.navigation.rename.as_ref().and_then(|(thread, field)| {
                (matches!(request, Request::RenameThread { .. }) && thread == &id)
                    .then(|| (field.clone(), field.read(cx).text().to_owned()))
            }),
            id,
        };
        if self.navigation.menu.as_deref() == Some(&operation.id) {
            self.navigation.menu = None;
        }
        self.navigation.managing = Some(operation.clone());
        self.navigation.error = None;
        Some(operation)
    }

    pub(super) fn finish_thread_management(
        &mut self,
        operation: ThreadManagement,
        reply: Result<ThreadReply, plait_client::host::Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.host.connection.epoch != operation.epoch
            || self
                .navigation
                .managing
                .as_ref()
                .map(|pending| pending.generation)
                != Some(operation.generation)
        {
            return;
        }
        self.navigation.managing = None;
        let result = match reply {
            Ok(reply) if reply.thread.id == operation.id => {
                self.apply_managed_thread(ThreadSummary::from(&reply.thread), cx)
            }
            Ok(_) => Err("Host returned a different thread. Refresh before trying again.".into()),
            Err(error) => Err(error.to_string()),
        };
        if let Err(error) = result {
            self.navigation.error = Some(error);
            cx.notify();
            return;
        }
        // A reply belongs to the field that sent it, not a later edit or focus.
        if let Some((sent_field, sent_text)) = operation.rename
            && self.navigation.rename.as_ref().is_some_and(|(id, field)| {
                id == &operation.id && field == &sent_field && field.read(cx).text() == sent_text
            })
        {
            if sent_field.focus_handle(cx).is_focused(window) {
                window.focus(&self.focus, cx);
            }
            self.navigation.rename = None;
        }
        cx.notify();
    }

    /// The draft under its project: selected while on screen, and discardable here.
    fn draft_row(&self, focus: &FocusHandle, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.draft_visible();
        row()
            .w_full()
            .h(px(ROW_HEIGHT))
            .gap_0()
            .relative()
            .child(
                nav_row(
                    "draft-thread",
                    format!(
                        "{}, not started. Sending its first message creates it here.",
                        self.current_draft_title()
                    ),
                    selected,
                )
                .w_auto()
                .flex_1()
                .min_w_0()
                .role(Role::TreeItem)
                .aria_level(2)
                .aria_selected(selected)
                .track_focus(focus)
                .pl(px(9.))
                .children(self.thread_machine_glyph(&self.machines.active))
                .child(icon("plus").size(px(12.)).text_color(rgb(colors().mint)))
                .child(
                    title(self.current_draft_title().to_owned()).text_color(rgb(colors().strong)),
                )
                .child(tag("draft-badge", "Draft", colors().subtle).flex_shrink_0())
                .on_activate(cx, |this, window, cx| {
                    this.show_tab(super::Workspace::Conversation, window, cx);
                    this.focus_composer(window, cx);
                }),
            )
            .child(
                icon_button("draft-discard-row", "close", "Discard new thread")
                    .on_activate(cx, |this, window, cx| this.discard_draft(window, cx)),
            )
            .into_any_element()
    }

    fn shortcut_row(
        &self,
        id: &'static str,
        label: &'static str,
        glyph: &'static str,
        tint: u32,
        action: &'static str,
    ) -> Control {
        // Only the key hint inherits this color. The label and glyph stay visible.
        nav_row(id, label, false)
            .h(px(30.))
            .text_size(px(13.5))
            .text_color(transparent_black())
            .group(id)
            .focus(|s| s.text_color(rgb(colors().subtle)))
            .aria_keyshortcuts(self.shortcut_aria(action))
            .child(icon(glyph).size(px(16.)).text_color(rgb(tint)))
            .child(title(label).text_color(rgb(colors().muted)))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .group_hover(id, |s| s.text_color(rgb(colors().subtle)))
                    .child(self.shortcut_label(action)),
            )
    }

    fn needs_me_row(&self, cx: &mut Context<Self>) -> Control {
        let count = self.needs_you();
        let (number, waiting) = needs_you_count(count);
        let tint = if waiting {
            colors().amber
        } else {
            colors().subtle
        };
        nav_row(
            "needs-me",
            format!("Needs you, {count}"),
            self.overview.is_some(),
        )
        .h(px(30.))
        .text_size(px(13.5))
        .aria_keyshortcuts(self.shortcut_aria("view.overview"))
        .aria_toggled(if self.overview.is_some() {
            Toggled::True
        } else {
            Toggled::False
        })
        .child(row().w(px(16.)).justify_center().child(dot(tint)))
        .child(title("Needs you"))
        // The count's room is kept at zero, so nothing shifts when it changes.
        .child(
            row()
                .w(px(24.))
                .flex_shrink_0()
                .justify_end()
                .when(waiting, |el| {
                    el.child(tag("needs-me-count", number, tint).font_weight(FontWeight::MEDIUM))
                }),
        )
        .on_activate(cx, Self::toggle_overview)
    }

    fn actions(&self, cx: &mut Context<Self>) -> impl IntoElement {
        column()
            .flex_shrink_0()
            .px_2()
            .pb_1()
            .gap(px(4.))
            .child(
                self.shortcut_row(
                    "new-local-thread",
                    "New thread",
                    "plus",
                    colors().mint,
                    "thread.new",
                )
                .on_activate(cx, |this, window, cx| {
                    this.close_overview(window, cx);
                    this.open_draft(window, cx)
                }),
            )
            .child(self.needs_me_row(cx))
            .child(
                self.shortcut_row(
                    "find-anything",
                    "Find anything",
                    "search",
                    colors().muted,
                    "palette.toggle",
                )
                .on_activate(cx, |this, window, cx| {
                    this.toggle_command_palette(window, cx)
                }),
            )
    }

    fn open_project_row(&self, cx: &mut Context<Self>) -> Control {
        nav_row("open-repository", "Open project…", false)
            .h(px(30.))
            .aria_keyshortcuts(self.shortcut_aria("repository.open"))
            .child(icon("folder"))
            .child(title("Open project…").text_color(rgb(colors().subtle)))
            .child(tag(
                "open-repository-shortcut",
                self.shortcut_label("repository.open"),
                colors().subtle,
            ))
            .on_activate(cx, |this, window, cx| {
                this.open_repository(&OpenRepository, window, cx)
            })
    }

    pub(super) fn next_needing_me(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((index, _)) = self.activity().next {
            let id = self.host.connection.threads()[index].id.clone();
            self.select_host_thread(id, window, cx);
        }
    }

    /// The window's machine and the state of its link, at the top of the
    /// sidebar. It opens the machine menu under it.
    fn machine_control(&self, cx: &mut Context<Self>) -> Control {
        let target = self
            .machines
            .connecting
            .as_ref()
            .and_then(|id| self.preferences.value.machines.get(id))
            .filter(|m| m.id != self.machines.active);
        let machine = self.machine_name();
        let link = self.machine_link();
        let summary = self.machine_summary();
        let hover = match target {
            Some(m) => format!("{summary} → {}… Switch machine…", m.name),
            None => format!("{summary}. Switch machine…"),
        };
        let hint = if self.shows_all_machines()
            && target.is_none()
            && link == plait_client::machine::Link::Connected
        {
            "All machines".to_owned()
        } else {
            plait_client::machine::switcher_hint(
                &machine,
                self.machine_reach(),
                link,
                target.map(|m| m.name.as_str()),
            )
        };
        let open = self.navigation.menu.as_deref() == Some("machines");
        toned_button("machine-switcher", "", Tone::Filled)
            .track_focus(&self.machine_trigger)
            .aria_keyshortcuts(self.shortcut_aria("machine.switch"))
            .h(px(30.))
            .w_full()
            .px(px(9.))
            .gap(px(6.))
            .min_w_0()
            .flex_shrink_1()
            .aria_label(hover.clone())
            .aria_expanded(open)
            .tooltip(move |_, cx| cx.new(|_| TextTooltip(hover.clone())).into())
            .child(link_mark(link))
            .child(
                icon("machine")
                    .size(px(14.))
                    .when_some(self.machine_tint(), |glyph, tint| {
                        glyph.text_color(rgb(tint))
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_shrink_1()
                    .truncate()
                    .text_color(rgb(colors().text))
                    .child(machine),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::NORMAL)
                    .text_color(rgb(colors().subtle))
                    .child(a11y_text("machine-switcher-hint", hint)),
            )
            .child(icon("down").size(px(12.)))
            .on_activate(cx, |this, window, cx| {
                if this.navigation.menu.as_deref() == Some("machines") {
                    this.close_machine_menu(window, cx);
                } else {
                    this.open_machine_picker(window, cx);
                }
                cx.notify();
            })
    }

    /// The switcher's row, under the top strip. Its bounds are kept so a
    /// press on it closes the open menu once, not closes and reopens it.
    fn machine_switcher(&self, cx: &mut Context<Self>) -> Div {
        row()
            .h(px(SWITCHER_HEIGHT))
            .mx_2()
            .mb(px(SWITCHER_GAP))
            .flex_shrink_0()
            .on_children_prepainted({
                let trigger = self.machines.trigger_bounds.clone();
                move |children, _, _| trigger.set(children.first().copied())
            })
            .child(self.machine_control(cx))
    }

    fn sidebar_foot(&self, cx: &mut Context<Self>) -> Div {
        row()
            .h(px(30.))
            .mx_2()
            .mb_2()
            .gap_1()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(colors().border))
            .child(div().flex_1())
            .when(self.update_available(), |el| {
                el.child(
                    toned_button("sidebar-update", "Update", Tone::Filled)
                        .h(px(24.))
                        .aria_label("Update available. Open Settings to install.")
                        .tooltip(|_, cx| {
                            cx.new(|_| {
                                TextTooltip("Update available. Open Settings to install.".into())
                            })
                            .into()
                        })
                        .on_activate(cx, |this, window, cx| {
                            this.navigation.menu = None;
                            this.show_settings(true, window, cx);
                        }),
                )
            })
            .child(
                icon_button("settings", "sliders", "Settings…")
                    .size(px(24.))
                    .aria_keyshortcuts(self.shortcut_aria("app.settings"))
                    .on_activate(cx, |this, window, cx| this.show_settings(true, window, cx)),
            )
    }

    pub(super) fn navigation(&self, height: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        column()
            .relative()
            .w(px(self.panel_width(super::panels::Panel::Sidebar)))
            .flex_shrink_0()
            .bg(rgb(colors().rail))
            .child(
                self.window_drag(row(), cx)
                    .h(px(TOP_STRIP))
                    .flex_shrink_0()
                    .pr(px(8.))
                    .justify_end()
                    .child(self.sidebar_toggle(cx)),
            )
            .child(self.machine_switcher(cx))
            .child(self.actions(cx))
            .child(self.navigation_controls())
            .child(self.tree(cx))
            .child(div().px_2().child(self.open_project_row(cx)))
            .child(self.sidebar_foot(cx))
            .when(self.navigation.menu.as_deref() == Some("machines"), |el| {
                el.child(deferred(self.machine_menu(height, cx)))
            })
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top(px(TOP_STRIP))
                    .bottom_0()
                    .w(px(super::panels::HANDLE))
                    .child(self.resize_handle(super::panels::Panel::Sidebar, cx)),
            )
    }
}

/// The sidebar's top strip, which moves the window and holds its toggle.
const TOP_STRIP: f32 = 44.;
const SWITCHER_HEIGHT: f32 = 30.;
const SWITCHER_GAP: f32 = 8.;
/// Where the machine menu opens: just under the switcher.
pub(super) const MACHINE_MENU_TOP: f32 = TOP_STRIP + SWITCHER_HEIGHT + 4.;

/// The link's state as a mark: mint when connected, sand when offline, and
/// the running mark while connecting.
fn link_mark(link: plait_client::machine::Link) -> AnyElement {
    use plait_client::machine::Link;
    let mark = match link {
        Link::Connecting => running_mark(px(10.)).into_any_element(),
        Link::Connected => dot(colors().mint).into_any_element(),
        Link::Offline => dot(colors().amber).into_any_element(),
    };
    row()
        .w(px(10.))
        .flex_shrink_0()
        .justify_center()
        .child(mark)
        .into_any_element()
}

/// A card's hover text: its title, then what the hidden second line would say.
pub(super) fn card_hint(
    title: &str,
    queue: Option<&str>,
    model: Option<&str>,
    harness: Option<&str>,
    age: Option<&str>,
) -> String {
    let mut text = title.to_owned();
    for part in [queue, model, harness].into_iter().flatten() {
        text.push_str(" · ");
        text.push_str(part);
    }
    if let Some(age) = age.filter(|age| !age.is_empty()) {
        text.push_str(&format!(" · updated {age}"));
    }
    text
}

/// The count `Needs you` draws, and whether it is sand. At zero it is dim and
/// draws no number; the row reserves the same room either way.
fn needs_you_count(count: usize) -> (String, bool) {
    if count == 0 {
        (String::new(), false)
    } else {
        (count.to_string(), true)
    }
}

/// Only archiving, with no remembered answer, needs a question.
fn needs_archive_question(archived: bool, skip: bool) -> bool {
    !archived && !skip
}

#[cfg(test)]
mod card_tests {
    use super::{card_hint, needs_you_count};

    #[test]
    fn hover_adds_only_what_the_hidden_line_would_say() {
        assert_eq!(card_hint("Fix it", None, None, None, None), "Fix it");
        assert_eq!(
            card_hint(
                "Fix it",
                Some("Waiting"),
                Some("Opus"),
                Some("Pi"),
                Some("6m")
            ),
            "Fix it · Waiting · Opus · Pi · updated 6m"
        );
        assert_eq!(
            card_hint("Fix it", None, Some("Opus"), None, Some("")),
            "Fix it · Opus"
        );
    }

    #[test]
    fn needs_you_is_dim_and_numberless_at_zero_and_sand_with_a_count() {
        assert_eq!(needs_you_count(0), (String::new(), false));
        assert_eq!(needs_you_count(3), ("3".to_owned(), true));
    }
}

#[cfg(test)]
mod archive_question_tests {
    use super::needs_archive_question;

    #[test]
    fn only_archiving_without_a_saved_choice_asks() {
        assert!(needs_archive_question(false, false));
        assert!(!needs_archive_question(false, true), "remembered choice");
        assert!(!needs_archive_question(true, false), "unarchiving is safe");
        assert!(!needs_archive_question(true, true));
    }
}
