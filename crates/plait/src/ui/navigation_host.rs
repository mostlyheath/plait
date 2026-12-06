//! Cross-checkout thread summaries and system notification dispatch.

use super::{Plait, host::WatchLease};
use gpui::*;
use plait_client::{
    host::{self, Request, ThreadSummary},
    navigation,
};
use std::collections::HashSet;

impl Plait {
    pub(super) fn initialize_navigation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(window, |this, window, cx| {
            // Another app may have changed the open file.
            if window.is_window_active() {
                super::actions::set_agents_menu(cx, this.has_agents_target());
                this.check_file(cx);
            }
            if window.is_window_active()
                && !this.settings_open
                && this.workspace.tab == super::Workspace::Conversation
                && this.conversation_snapshot().is_some()
                && let Some(id) = this.host.thread.selected.clone()
            {
                this.mark_thread_read(&id, cx);
            }
        })
        .detach();
        if cfg!(test) {
            return;
        }
        let view = cx.weak_entity();
        let handle = window.window_handle();
        cx.on_system_notification_response(move |response, cx| {
            let Some(id) = response.tag.strip_prefix("plait-thread:") else {
                return;
            };
            let id = id.to_owned();
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    if this
                        .host
                        .connection
                        .threads()
                        .iter()
                        .any(|thread| thread.id == id)
                    {
                        this.select_host_thread(id, window, cx);
                        window.activate_window();
                    }
                });
            });
        });
    }

    pub(super) fn mark_thread_read(&mut self, id: &str, cx: &mut Context<Self>) {
        self.dismiss_toast(id, cx);
        if self.lists().unread.contains(id) {
            self.update_lists(
                |lists| {
                    lists.unread.remove(id);
                },
                cx,
            );
            self.refresh_tab_rows();
        }
        if !cfg!(test) {
            cx.dismiss_system_notification(&format!("plait-thread:{id}"))
                .detach();
        }
    }

    pub(super) fn watch_all_threads(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.watch_workspace(window, cx);
        self.refresh_host_worktrees(cx);
        self.navigation.watch = None;
        self.admission.queue = false;
        self.navigation.generation += 1;
        let generation = self.navigation.generation;
        self.navigation.loading = true;
        self.navigation.error = None;
        let executor = cx.background_executor().clone();
        let client = self.host_client();
        let task = cx.background_executor().spawn(async move {

            // Subscribe first, so changes during pagination remain in the inbox.
            let queue = host::checkout_queue::available(&client)?;
            let lists = client.subscribe_threads_queue(true, queue)?;
            let lease = WatchLease { cancel: Some(lists.cancel_handle()), executor };
            let mut all = Vec::new();
            let mut cursor = None;
            let mut cursors = HashSet::new();
            loop {
                let reply: host::ThreadsPage = client.request(&if queue { Request::ListThreadsQueue { archived: true, limit: 200, cursor } } else { Request::list_threads_page(None, Some(200), cursor, true) })?;
                navigation::merge_threads(&mut all, reply.threads).map_err(host::Error::Protocol)?;
                cursor = reply.next_cursor;
                if cursor.is_none() { break; }
                if !cursors.insert(cursor.clone()) || all.len() >= 20_000 {
                    return Err(host::Error::Protocol("Thread listing exceeded its pagination limit. Refine the host's stored threads.".into()));
                }
            }
            Ok::<_, host::Error>((lists, lease, all, queue))
        });
        cx.spawn_in(window, async move |this, cx| {
            let (mut lists, lease, all, queue) = match task.await {
                Ok(value) => value,
                Err(error) => {
                    let _ = this.update_in(cx, |this, _, cx| {
                        this.thread_list_failed(generation, error, cx)
                    });
                    return;
                }
            };
            let registered = this
                .update_in(cx, |this, window, cx| {
                    if generation != this.navigation.generation {
                        return false;
                    }
                    this.navigation.watch = Some(lease);
                    this.admission.queue = queue;
                    this.initial_thread_list(all, window, cx);
                    true
                })
                .unwrap_or(false);
            if !registered {
                cx.background_executor()
                    .spawn(async move {
                        drop(lists);
                    })
                    .detach();
                return;
            }
            let mut previous_live_ids = HashSet::new();
            while let Some(result) = lists.next().await {
                let keep = this
                    .update_in(cx, |this, window, cx| {
                        if generation != this.navigation.generation {
                            return false;
                        }
                        match result {
                            Ok(live) => {
                                let (relabel, ended) = this.worktree_summaries(&live);
                                let graph_changed = this.graph_summaries_changed(&live);
                                let live_ids: HashSet<_> =
                                    live.iter().map(|thread| thread.id.clone()).collect();
                                let automation_removed = previous_live_ids
                                    .difference(&live_ids)
                                    .any(|id| this.automations.by_thread(id).is_some());
                                previous_live_ids = live_ids;
                                let automation_changed = this.automations.supported
                                    && (automation_removed
                                        || live.iter().any(|thread| {
                                            this.automations.by_thread(&thread.id).is_some()
                                                && this
                                                    .host
                                                    .connection
                                                    .threads()
                                                    .iter()
                                                    .find(|old| old.id == thread.id)
                                                    .is_none_or(|old| {
                                                        thread.updated_at >= old.updated_at
                                                            && old != thread
                                                    })
                                        }));
                                let review_changed = live.iter().any(|new| {
                                    new.checkout == this.host.creation.checkout
                                        && this
                                            .host
                                            .connection
                                            .threads()
                                            .iter()
                                            .find(|old| old.id == new.id)
                                            .is_none_or(|old| old.status != new.status)
                                });
                                if let Err(error) = this.host.connection.merge_threads(live) {
                                    this.thread_list_failed(
                                        generation,
                                        host::Error::Protocol(error),
                                        cx,
                                    );
                                    return false;
                                }
                                if review_changed {
                                    this.refresh_turn_review(cx);
                                }
                                this.worktrees_after_summaries(relabel, ended, cx);
                                if graph_changed {
                                    this.refresh_graph_after_summaries(cx);
                                }
                                this.sync_agent_cards(cx);
                                this.apply_thread_activity(false, window, cx);
                                this.reconcile_checkout_waits(window, cx);
                                this.rebuild_projects(cx);
                                this.open_pending_automation_thread(window, cx);
                                this.open_pending_machine_thread(window, cx);
                                if automation_changed {
                                    this.refresh_automations(cx);
                                }
                                this.capture_session(cx);
                                cx.notify();
                                true
                            }
                            Err(error) => {
                                this.thread_list_failed(generation, error, cx);
                                false
                            }
                        }
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
            cx.background_executor()
                .spawn(async move {
                    drop(lists);
                })
                .detach();
        })
        .detach();
    }

    pub(super) fn initial_thread_list(
        &mut self,
        all: Vec<ThreadSummary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.navigation.loading = false;
        self.host.connection.set_threads(all);
        self.sync_agent_cards(cx);
        self.apply_thread_activity(true, window, cx);
        self.reconcile_checkout_waits(window, cx);
        self.rebuild_projects(cx);
        self.tabs.identity.catalog_ready = true;
        self.verify_tab_identity(window, cx);
        self.try_restore_tabs(window, cx);
        self.restore_thread_selection(window, cx);
        self.open_pending_automation_thread(window, cx);
        self.open_pending_machine_thread(window, cx);
        self.open_pending_machine_draft(window, cx);
        cx.notify();
    }

    fn thread_list_failed(&mut self, generation: u64, error: host::Error, cx: &mut Context<Self>) {
        if generation != self.navigation.generation {
            return;
        }
        self.navigation.watch = None;
        self.navigation.loading = false;
        self.navigation.error = Some(format!("Thread updates paused: {error}"));
        cx.notify();
    }

    fn apply_thread_activity(
        &mut self,
        initial: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.preferences.loaded {
            return;
        }
        let visible = (window.is_window_active()
            && !self.settings_open
            && self.workspace.tab == super::Workspace::Conversation
            && self.conversation_snapshot().is_some())
        .then_some(self.host.thread.selected.as_deref())
        .flatten();
        let mut lists = self.lists().clone();
        let notifications = lists.observe(self.host.connection.threads(), visible, initial);
        self.update_lists(|current| *current = lists, cx);
        if cfg!(test) {
            return;
        }
        self.retain_toasts(cx);
        // In front, an alert is a toast; in the background, or behind Settings
        // or an enlarged image, a system notification.
        let active = window.is_window_active() && self.toasts_visible();
        for id in notifications {
            let Some(thread) = self
                .host
                .connection
                .threads()
                .iter()
                .find(|thread| thread.id == id)
            else {
                continue;
            };
            let title = self.thread_title(&id);
            let detail = format!(
                "{} · {}",
                plait_client::state::project_name(&thread.checkout),
                navigation::state_label(thread)
            );
            if active {
                self.show_toast(&id, title, detail, cx);
            } else {
                // A newer state replaces a toast this thread showed earlier.
                self.dismiss_toast(&id, cx);
                window.request_attention();
                cx.show_system_notification(SystemNotification {
                    tag: format!("plait-thread:{id}").into(),
                    title: title.into(),
                    body: detail.into(),
                    actions: Vec::new(),
                });
            }
        }
    }

    /// Git resolves subdirectories and symlinks to the same checkout root as
    /// the host. Only an accepted repository result reaches this method.
    pub(super) fn normalize_checkout(&mut self, cx: &mut Context<Self>) {
        if self.host_workspace.checkout_carried {
            return;
        }
        let Some(root) = self
            .state
            .repository
            .snapshot()
            .ready()
            .map(|snapshot| snapshot.root.clone())
        else {
            return;
        };
        if root == self.host.creation.checkout {
            return;
        }
        let previous = std::mem::replace(&mut self.host.creation.checkout, root.clone());
        self.state.repository.data.path = root.clone();
        self.update_lists(
            |lists| {
                lists.opened.retain(|path| path != &previous);
                lists.open(&root);
            },
            cx,
        );
        self.rebuild_projects(cx);
        self.capture_session(cx);
    }

    pub(super) fn rebuild_projects(&mut self, cx: &mut Context<Self>) {
        self.navigation.invalidate_projects();
        let machine = self.current_machine();
        self.state.projects = navigation::projects(
            self.host.connection.threads(),
            self.lists(),
            &self.host.creation.checkout,
            &machine,
            self.host_is_local() && !self.host_workspace.checkout_carried,
        );
        self.no_project = plait_client::model::Project {
            checkout: self.host.creation.checkout.clone(),
            name: "No project".into(),
            machines: vec![machine],
        };
        self.refresh_tab_rows();
        let paths = self
            .state
            .projects
            .iter()
            .map(|project| project.checkout.clone())
            .collect::<Vec<_>>();
        let pending = paths
            .into_iter()
            .filter(|path| !self.navigation.available.contains_key(path))
            .collect::<Vec<_>>();
        if pending.is_empty() {
            return;
        }
        let generation = self.navigation.generation;
        let local = self.host_is_local();
        let task = cx.background_executor().spawn(async move {
            pending
                .into_iter()
                .map(|path| {
                    // The remote host owns checkout availability.
                    let available = !local || path.is_dir();
                    (path, available)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.navigation.generation {
                    return;
                }
                this.navigation.available.extend(results);
                this.sync_composer(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn apply_managed_thread(
        &mut self,
        mut summary: ThreadSummary,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        // Queue position comes only from the list watch, never from a management snapshot.
        if let Some(index) = self.thread_index(&summary.id) {
            summary
                .checkout_queue
                .clone_from(&self.host.connection.threads()[index].checkout_queue);
        }
        self.host.connection.merge_threads(vec![summary])?;
        self.rebuild_projects(cx);
        self.capture_session(cx);
        cx.notify();
        Ok(())
    }
}
