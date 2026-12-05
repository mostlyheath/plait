# Changelog

What changed in each Plait release up to v0.1.0-preview.92, newest first.
Later releases publish their notes on their
[GitHub release page](https://github.com/mostlyheath/plait/releases), from the
notes added to [changes/](changes/README.md) since the release before.

## v0.1.0-preview.92

### Changed

- The machine now leads the thread header and the message box. The window no longer draws a tinted line along its top edge. The message box shows the machine as a tinted chip; in a draft with more than one saved machine it opens the machine picker.
- The machine filter above the sidebar is gone. The sidebar lists only this window’s machine; choose All machines in the machine menu to list every machine’s threads, each marked with its machine.
- Settings groups related controls into cards. In New threads, Pi’s card holds Approvals, and the Codex and Claude Code cards each hold Permissions.

### Fixed

- While an agent writes files, the branch under the message box and the Commit button in the header stay in place instead of flickering.
- "Add to thread…" on a Linear issue adds the issue to the chosen thread's message box again. Before, nothing was added.

## v0.1.0-preview.91

### Changed

- Agent harness rows in Settings now show just the name and a short state, such as Ready or Not installed. Versions and other details are in the row's hover text.
- Settings has six pages. Agents are on New threads, Linear is on Providers, and the version and update check are in one line at the foot. Rarely changed settings, such as fonts, the naming model, and build caches, are under Advanced, which starts closed. The host's connection line shows only when it is not connected.
- In Settings, a machine, a provider, and a shortcut each show their main control and a ⋯ button; the rest of their actions, including Rename, Remove, Sign out, Clear and Reset, are in that button's menu. Switch machines from the machine menu at the top of the sidebar, and use the command palette to reload providers.
- Project settings now opens on whether commands are sandboxed. Build output and the Pi agent's instructions, skills, and prompt templates are under Advanced, which starts closed; the Worktrees row is gone (File → Worktrees and the project's sidebar menu still open them), and Refresh for the agent setup is in the command palette.
- Plait now uses one name for each idea. Pi's question before an edit or command is Approvals, with the choices Ask each time and Automatic. Whether a project's commands run sandboxed is its command policy. Permissions is kept for Codex and Claude Code. When a checkout is busy, a thread and a draft both offer Own worktree or Wait.
- A Linear issue's Edit and Open in Linear are in one ⋯ menu, its labels show when you point at it, and Refresh is in the command palette. The machine menu shows its search field only when more than eight machines are saved.
- Boxes no longer have a coloured line down one side. The current heading in a document's outline and the selected hunk in Changes are shown by a deeper fill, tool details sit in a box, and only quoted text keeps a thin line on its left.
- Spacing in the interface now follows one scale, so gaps and padding are a little more even from view to view. Some rows, bars, and Settings pages shift by a point or two.

### Fixed

- Messages about a machine no longer stay in Settings forever. Removing a machine removes them, a "Checking whether Plait is on" line ends with its check, and a failure to reach a machine clears after ten seconds unless that machine is still failing.
- The naming model picker in Settings now updates while it is open, so models appear when the host finishes reading provider keys, and a model that signs out is no longer listed.
- A selected row in a menu, picker or the command palette is now easy to tell from the rows around it in every theme, dark and light.

### Removed

- Unused full-width History and Files views and unused commands were removed; nothing on screen changes.

## v0.1.0-preview.90

### Changed

- In Changes, a Markdown file has one Open button, which opens it in Files in the view last used for that file, and Uncommitted no longer repeats the file count that the Changes tab shows.
- The Automations section of the sidebar shows once you have an automation, and an open automation's header says only when the next run is. Edit and Delete move to the card's menu and the command palette, and the form no longer repeats the schedule or says nothing is scheduled until you press Create.
- Diagnostics (Cmd-Shift-D) moved into View → Show, where a check mark shows it is on, and it now stays on across restarts.
- The sidebar shows each thread on one line; hover for its model, or turn on View → Show → Thread Models to see it under every thread. Needs you has no number when nothing waits, a project's other machines are in its menu, and Every thread and the start screen no longer repeat Find, New thread, or the project and machine.
- The message box says less: Runs on is gone from an open thread, context use shows only from 75%, and the machine, project, and branch sit under the box only where the header does not show them. A new thread says only that nothing is created until you send, and the changed-files strip drops the word Uncommitted.
- A turn now says how it ended once, a failed turn keeps its error message on its closing line, and Undo on an earlier turn appears when you point at it or Tab to it. The step count and "no files changed" are under View → Show → Counts and Hints, and a loaded conversation no longer says "Beginning of conversation" at its top.
- The Changes panel says less: the staging switch and Stage all or Unstage all appear only when they apply, the line-number hint shows once, results such as "Staged 1 file" leave after five seconds, and Discard turns red only when you point at it.
- With the sidebar open, the header no longer repeats the machine and project the sidebar already shows; View → Show → Header Chips brings them back. The Working label appears in the header only when the end of the conversation is out of view, Commit… is outlined and hidden while the panel's own Commit button is on screen, and the panel closes from the header's panel button instead of a second close button.
- Files, History, Worktrees and the Graph draw less. The Files header keeps the name and Editor, with the line count and size on hover; Find, Open File…, Show in Finder, Check Links and Refresh stay on their keys, in the menus and in the command palette. Worktrees says the counts once, and the Graph's node count is under View → Show → Counts and Hints.
- The approval card now says once that it is waiting, shows the summary first, and puts the whole call right under it. A call that is just a plain command is shown as the command; every other call is shown exactly as before.

## v0.1.0-preview.89

### Changed

- Stillwater Light is the default light theme. Plait keeps your saved theme, and Plait Light remains available in Appearance. The Teal machine tint is a little greener in light themes, so it is not mistaken for the blue that means running.

## v0.1.0-preview.88

### Added

- **Create and run once now** in the automation form creates the automation, starts one run as soon as it is set up, and opens its thread, so you can see what a run does before the schedule first fires.
- The automation form shows a schedule's next three run times, in its time zone, before you create or save it. A one-time schedule whose time has already passed says it would not run.
- An automation's thread now has Runs at the top: a list of each time it was due, newest first, in the automation's time zone, saying whether the run started, was skipped or was missed, and why. In a Git project a run that started also says how its turn ended, and clicking a run scrolls to its message.
- A new thread's draft can choose its machine: click Runs on in the message box, pick a saved machine, and the window moves there and opens the draft in the same project with what you typed. A project that exists only on another machine has New thread on that machine on its row.
- A saved machine can be renamed, and its connection edited, from its row in Settings → Machines. Editing a connection runs the same checks as adding a machine and saves only when the machine answers. Both keep the machine's drafts and tabs.
- The machine menu opens with a search field: type part of a machine's name or address to filter the list, then press Return to switch to it.
- The machine menu says what every saved machine is doing: how many threads are working, how many need you, and how many automations it has, or that it cannot be reached. Plait keeps a quiet connection to each saved machine for this, starting a few seconds after launch. Each row also shows its Ctrl-number.
- The Add a machine sheet suggests machines under its field: the host aliases in your SSH configuration and the Linux and macOS machines Tailscale lists, with whether each is online. Click one to type it. Both are read on this Mac and sent nowhere.
- Give a machine a tint in Settings → Machines: None, or one of eight swatches. A tinted machine's chip in the header, its glyph in the sidebar and the message box, and a thin line along the top of the window take that colour, so windows on different machines are easy to tell apart.
- With more than one machine saved, the sidebar lists every machine's projects and threads. A project that is also on another machine names it, a thread on another machine carries that machine's name, and clicking it moves the window there and opens the thread.
- With more than one machine saved, a row above the projects chooses whose work the sidebar lists: All, or one machine. Listing another machine does not move the window to it.

### Changed

- The model picker lists only models from providers you are signed in to. Codex and Claude Code models can now be starred too, so favorites stay at the top of every model picker.
- Add machine… now opens a sheet that asks only for the machine: a name, user@host, or an SSH alias. Continue reaches it over SSH, looks for Plait's host and connects, showing each step, and says what to try when one fails. A machine without Plait can be given it from the same sheet. Nothing is saved until the machine answers; then you can change its name and switch to it or add it without switching. The SSH port, the store path and a direct Tailscale connection are under Connection options.
- An automation's card now shows its thread's state the way a thread card does: working, Approve, Failed, Interrupted or Done. The schedule and Paused are on the second line, and the latest run on the third, where an accepted run reads "Started" instead of "Queued". A card has a menu, on its button or a right-click, with Run now, Pause or Resume, Edit and Delete, and a failed set-up offers Edit and try again.
- In the automation form, the time, the date of a one-time run and the time zone are chosen from lists you can search, instead of typed in a set format. Each list still takes a typed value, such as 07:45 or a later date.
- The automation form asks for the instructions first, then when, where and which agent, and reads the automation back in one sentence before you create it. It names the machine the automation will live on, and suggests a name from the instructions until you type your own.
- The automation form asks where it works as two choices, **Its own worktree** or **In place**, and moves the catch-up window under **Options** as a choice for a missed run: start it if it is not too late, skip it, or a window of your own.
- In the machine menu, a switch that failed now says why under that machine, with Retry and Edit connection. Each machine's row opens, from the chevron at its right, to how it is reached and to Rename, Edit connection and Remove.
- The machine control moved from the foot of the sidebar to its top, above New thread. It shows the machine's name and how it is reached (This Mac, SSH or Tailscale), says Connecting… or Offline when it is not connected, and opens the machine menu under it. The foot keeps Update and Settings.
- The header now names the machine a window works on, in a chip before the project that stays when the sidebar is hidden. The message box says "Runs on" with the machine's name, and the window title names this Mac as it does a remote machine.
- Needs you now counts what waits for you on every machine the sidebar lists, and its overview shows what waits on other machines, each opening on its machine in one click.

### Fixed

- The Automations header in the sidebar no longer overlaps New automation… when both are highlighted.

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

