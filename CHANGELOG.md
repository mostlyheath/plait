# Changelog

What changed in each Plait release, newest first. Notes for the next release
wait in [changes/](changes/README.md) until a release collects them.

## v0.1.0-preview.87

### Added

- Automations: the sidebar's Automations section runs instructions on a schedule on the host, even with the app closed. Make one with New automation…, from a thread's ⋯ menu, or by asking Pi for something on a schedule and pressing Review and create. Each automation has Run now, Pause, Edit and Delete.

### Changed

- The project’s **…** menu opens beside its sidebar row, like the thread menu. You can also right-click the project to open it.
- The conversation shows the latest five calls in each group of tools. Expand the group to see earlier calls. To see reasoning traces, turn on Show reasoning traces in Appearance settings.

### Fixed

- After you link a project to a Linear team, its Issues tab shows the team’s issues straight away, without restarting Plait. Refresh also checks the link again, and if the link can’t be read the tab offers Try again.

## v0.1.0-preview.86

### Added

- Preview users can update to the official release when it is published.

### Changed

- A thread's actions menu now opens beside the thread instead of at the bottom of the sidebar. Switching from a thread menu or archive confirmation to another thread’s menu keeps the original focus target for Escape. Right-clicking a thread closes Show All Tabs. Only the open thread’s menu shows keyboard shortcuts. Cmd-Option-R renames the open thread and Cmd-Option-A archives or unarchives it. Archiving by shortcut, the Thread menu, or the palette asks first; tick Remember this setting to stop asking, or change it under Settings → Keyboard.
- The installer and install script describe Plait as a release rather than a preview, and no longer say remote hosts are unavailable.
- Per-thread build caches are now removed when a thread is archived (once idle) and automatically capped at the smaller of 20 GB or 10% of free disk space using oldest-used eviction, never removing an active thread's cache. Settings → Machines shows the current machine's build-cache size with a confirmed Clear control for idle threads.
- The sidebar machine menu shows saved addresses and offers reconnect, host updates, and switch retries. Switch machines by name in the command palette or by number with Ctrl-1 through Ctrl-9. The menu keeps your highlighted machine when connection status changes and closes when focus moves away. Switching machines dismisses the previous machine’s pickers and dialogs. Retrying an unconfirmed thread creation uses its original machine, checkout identity and request. Retrying the switch to This Mac after a confirmed removal completes that removal. Choosing This Mac during a startup connection saves that choice. Machine palette hints follow the installed shortcuts, and removing the active remote returns to the saved local machine.

### Fixed

- A commit message typed just before a remote machine dropped its connection is no longer lost when you switch machines. Plait keeps it on this Mac and gives it back when you return.
- Stage All Changes leaves other projects alone in Worktrees. Undo in a commit field stays within its tab. Long Find queries no longer block tab switching, very long file lines use less memory, and Quick Open explains when a checkout is empty or its files could not be listed.
- Plait shows dirty-file warnings in large checkouts and checks worktrees without running submodule filters. Closing a Tailscale link frees its connection. Linux host updates work without the SQLite command-line tool. Choosing Push in the Git menu can no longer pull changes.
- After an interrupted Linear account switch, Plait no longer shows the previous account’s cached teams or issues, even when offline.
- After saving a Linear edit, Plait shows the refreshed version alongside your draft if the text differs. If it cannot verify the save, it tells you and keeps your draft.
- Changes now stays up to date when files are staged or unstaged outside Plait in a linked worktree.
- Switching machines restores each machine’s own tabs. Automation cards update after placement and scheduled runs, and show Delete errors beside the confirmation.
- Undo after a discard no longer overwrites a change you saved to that file afterwards. Plait leaves the newer edit in place and says why. A remote machine gets this once its host is updated.

## v0.1.0-preview.85

### Added

- Settings → About lists the licenses for the software, fonts and artwork bundled with Plait. SECURITY.md explains how to report a vulnerability privately.

### Fixed

- Rendered Markdown wraps to the panel and reflows as you resize it; long code lines scroll sideways instead. Editor opens the file you're looking at, at the line you're on, including in worktrees.
- A thread started in a plain folder that later becomes a Git repository now protects your uncommitted edits and records its runs for Undo.
- Discarding a hunk is refused if the change has moved on since you reviewed it, Delete keeps a copy of an untracked file before removing it, and Unstage All no longer cancels a merge in progress.
- Installs and updates come from mostlyheath/plait, and hosts report their full preview version.
- A leftover steering message keeps its own approval setting, and when Codex or Claude Code interrupts a turn, queued follow-ups wait instead of starting.
- A slow commit, such as one with a long pre-commit hook, no longer disconnects every thread on that host.
- A failed or cancelled Wait message no longer loses its attached images when the draft already has content. Plait keeps your draft in place, copies any recovered text to the clipboard, and attaches recovered images that fit within the 4-image and 5 MiB limits.

## v0.1.0-preview.84

### Added

- Markdown files open rendered, with a Source switch, heading outline, Find, checkout images, and a check for broken local links.
- Stillwater Light joins the light themes in Settings → Appearance.

### Changed

- The disk image now holds only Plait and an Applications shortcut, so installing is one drag. The one-time Open Anyway step is described in the guide.

### Fixed

- If Plait can’t read your saved Linear drafts, it protects them and tries again when you reopen Issues.
- Cmd-Y opens History by default, instead of the macOS screenshot key. Cmd-Shift-C commits staged changes when the commit message already has focus and Commit is enabled; otherwise it takes you to the message.

## v0.1.0-preview.83

### Added

- Create Linear issues and edit their title and description from the Issues tab, with images uploaded to Linear shown in the description. Nothing is sent until you press Save, unsaved text survives quitting, and Plait checks for changes in Linear before sending an edit.

### Changed

- Worktrees and Linear issues have a close button in their header that returns you to the tab you were on, so you can get back to your threads when thread tabs are hidden.

### Fixed

- In the Linear issues tab, long issue titles are shortened inside the list instead of running underneath the issue details.
- Unsent drafts, message-box text, waiting messages and each thread's approval choice are kept separately for each machine, so work typed for one machine never appears on, or is sent to, another, and nothing you type is lost when you switch machines, reconnect or quit.

## v0.1.0-preview.82

### Added

- Claude Code can be set up straight from a new thread's harness list or the command palette; both open Settings → Agents and start the one-time download.
- Threads can be named by a model you choose in Settings → New threads → Thread naming. It's off until you pick a model, sends only the first message, and never renames a thread you named yourself.

### Changed

- The message box's model, permissions and harness controls stay on one line in narrow windows, and the "patch changed" note on a restored tab is shown as information beside the diff, not as an error.

### Fixed

- Check for Updates opens Settings on the About tab.
- The thread header keeps its title readable and shortens long project and branch names in the middle instead of collapsing them to dots; the branch icon draws correctly.
- The Linear issues view opens as a tab straight away, shows issue descriptions as formatted Markdown that scrolls, and lets you change an issue's status.
- Folding a project, and the result of removing a worktree, apply only to the machine they happened on.
- API keys your shell exports, used as $NAME or ${NAME} in ~/.pi/agent/models.json or by built-in providers, now work in the app. They're used only for provider requests and never reach commands or Git hooks. Changing a custom endpoint's server forgets its saved key.
- A rename or generated name made while a queued message was starting is no longer reverted.
- After a host restart, an interrupted run is recorded against the right turn, even when a follow-up was queued behind it.
- A run that fails to start explains why, even on a slow machine, and a tailnet host that refuses this device says so clearly.
- Creating a thread in its own worktree, in a project with a running thread, no longer warns that the worktree changed on disk.

