# Plait user guide

Plait is a native Mac app (Apple Silicon, macOS 15 or later) for working with coding agents through a separate host process. Closing or updating the app never stops accepted work. The bundle declares macOS 15, while packaging CI runs on macOS 26; older-system runtime acceptance is not yet complete.

Plait is not an IDE: no editor, embedded terminal, merge, or rebase. Files are read-only, and Open in Editor or Terminal uses the commands you choose in **Settings → Editor**.

## Install and updates

Download the **DMG** from [GitHub Releases](https://github.com/mostlyheath/plait/releases), open it, and drag **Plait** into **Applications**. Open Plait from Applications; on first launch it sets up its local host automatically. You need Git and a model provider account. No Xcode, Rust, or separate Node installation is required; the host bundles pinned Node **26.12.0** and its runtime.

For a command-line install or update (run as your normal user, never under `sudo`):

```sh
curl --proto '=https' -fsSL \
  https://raw.githubusercontent.com/mostlyheath/plait/main/scripts/install.sh |
  bash
```

Use `--version <tag>` to pin a release or `--download <dir>` to verify and save the archive without installing. Initial script downloads verify SHA-256 checksums over HTTPS (detecting corruption, not publisher identity).

**Signing:** Plait releases are signed with a Developer ID and notarized by Apple, so they open without a Gatekeeper prompt, and the install script has Gatekeeper check what it downloads. Earlier previews were ad-hoc signed: the script installs one of those only with `--allow-unsigned`, and its first open needs **System Settings → Privacy & Security → Open Anyway**, once. Do not disable Gatekeeper. An earlier root-owned system-wide package install (`.pkg`) migrates once with the Terminal command above, which asks for administrator access once; threads, drafts, and credentials are preserved.

### In-app and headless updates

**Plait → Check for Updates…** (and the **Check for Updates** button at the foot of Settings) checks GitHub Releases for the newest signed manifest (`update.json`, verified with an embedded Ed25519 public key before trusting versions, sizes, or SHA-256 digests). Plait also checks quietly at launch and shows an **Update** button at the foot of the sidebar when a release is available.

**Install and Restart** replaces `/Applications/Plait.app`, installs the new host, restarts it, and reopens Plait with your tabs and drafts intact. Updates refuse to install while any thread is running or awaiting approval; finish or stop active runs first. Independent client and server updates are planned ([Releasing](RELEASING.md#independent-client-and-server-releases)).

On a headless Mac host, run `plait-host update --check` and `plait-host update`. For Linux hosts, see [Remote hosts](REMOTE.md#set-up-a-linux-host).

### From a source checkout

Contributors can install a working tree as this Mac's per-user app and host:

```sh
scripts/update-installed-macos.sh
```

If runs are active, a changed host is staged rather than restarted; activate it later with `--activate-host` (or stage explicitly with `--stage-host`). See [Releasing](RELEASING.md#packaging-and-signing) for building distributable packages.

## First launch and the local host

Plait separates the desktop client from the host daemon (`plait-host`). On first launch from Applications, if no local host is running or installed, Plait unpacks its bundled host into `~/Library/Application Support/Plait/Host`, registers a per-user LaunchAgent (`dev.plait.host`), and connects to its owner-only socket at `~/.local/share/plait/host.sock`.

First launch only installs a missing local server. It leaves alone:

- any host launchd already runs (including one with active work);
- any host answering on the default socket (such as a manually started development host);
- an existing installed host release that is stopped (it registers that release rather than downgrading).

First launch does nothing for source builds or when `PLAIT_HOST_STORE` points to a development store. If opened directly from a mounted DMG or Downloads, Plait asks you to drag it to Applications first.

The client negotiates host protocol versions **1 through 7** per request and degrades gracefully when connected to an older host, disabling only controls that host does not support.

## Machines

With the sidebar hidden, the header names the machine this window works on, in a chip before the project, and it stays there when the window is too narrow for the project and branch. With the sidebar open, the sidebar's machine control and the thread's own row say the machine and project, so the header leaves both chips out until **View → Show → Header Chips** is on; it also keeps them for a view the sidebar has no row for (Worktrees, Linear issues, the Graph), or a thread whose row it is not listing, such as one in a folded project. Hover over it for how the machine is reached and whether it is connected. With thread tabs the header has no chips, so the branch sits under the message box, with the machine and project when Header Chips is on or the sidebar is hidden; when the window is under 760 wide, the project and branch sit there the same way. The window title is **Plait — _machine_** on every machine, this Mac included.

The machine control is at the top of the sidebar, above **New thread**: a dot for the link (the running mark while connecting), the machine's name, and **This Mac**, **SSH** or **Tailscale** for how it is reached; when the machine is not connected it says **Connecting…** or **Offline** instead. Click it, or the machine chip in the header, or press **Ctrl-M**; the menu opens under it. Each row shows a machine's state: a mint dot when its host answers, a hollow one when it does not, and under its name what the host reports, such as **2 working · 1 needs you · 3 automations**, or **Not reachable**. The current machine says **This window**. Hover over a row for how the machine is reached. Plait keeps a connection to each saved machine for this; it starts a few seconds after launch, reads every 20 seconds, and tries a machine that is off less and less often, up to every five minutes. With more than eight saved machines the menu opens with a search field focused: type part of a machine's name or address to filter the list. With eight or fewer it has no field, because the whole list fits. Use the arrow keys and Return to choose, or Escape to close. **Ctrl-1** through **Ctrl-9** choose machines in list order. The command palette also lists each machine by name. In **Settings → Keyboard**, you can change individual machine shortcuts and assign keys to machines beyond the ninth. Bindings follow list order.

While a switch connects, the control shows the current machine and, after an arrow, its destination. If it fails, the menu says why under that machine, with **Retry** and **Edit connection…**. The chevron at the right of a row opens that machine's details: how it is reached, its host's version when Plait has read it, and **Rename…**, **Edit connection…** and **Remove…** (removal is confirmed in Settings). An offline machine offers **Reconnect**. After a host update check finds a release, **Host update** opens its settings. **Add machine…** opens the Add a machine sheet.

**Settings → Machines** selects which machine's host this window works with: **This Mac**, or another Mac or Linux machine over **SSH** or **Tailscale**. Each window works with one machine at a time. With more than one machine saved, the sidebar also lists the other machines' projects and threads, as each machine last reported them (Plait asks every 20 seconds). A project that is also on another machine says so in its **…** menu and when you hover over its row, and the copies are matched by the repository's first commit, so the folders may have different paths. A thread on another machine carries that machine's name and glyph on its second line; click it and the window moves to that machine and opens the thread. A machine that has stopped answering keeps its threads in the list, greyed, with **Not reachable**. A project hidden on its own machine is not listed. Above the projects, **All** or a machine's name chooses whose work is listed; with more than three machines saved the choice is a menu. Listing another machine does not move the window to it, and hides this machine's threads and automations until you choose **All** or this machine again. The choice is kept on this device. **Needs you** counts what waits for you on every listed machine, and its overview shows what waits on the others under **On other machines**; click one to go to it. A machine that is not answering is not counted. In a new thread's draft, **Runs on _machine_** in the message box is a control: click it to list the saved machines, each with the folder this project has there, and choose one. The window moves to that machine and opens the draft there, in the same project when that machine has it, with what you typed. Nothing moves until the machine answers, and the draft you left keeps its words. A project that exists only on another machine has **New thread on _machine_** on its row, which does the same. The keyboard shortcuts that step through threads, **Next Thread Needing Me** among them, still cover only the window's machine. The open folder belongs to the machine it was chosen on: after a switch, the window opens one of the new machine's projects and never lists or saves the other machine's folder as its own. Folding a project folds it only on that machine. A worktree removal that finishes after a switch or a reconnect changes the lists, and shows its result, only on the machine it ran on, once that machine's host is checked.

**Saved work per machine.** Unsent work belongs to the machine entry selected in Plait when you typed it:

- **Unsent drafts, thread message boxes, waiting messages and a thread's approval choice** are saved for that machine and shown only while it is selected. A thread with the same ID on another machine, or in another folder, neither shows nor changes them. Reinstalling a machine's host keeps its saved work, because the work belongs to the machine entry, not to that host's identity.
- **Typing is always saved,** including during a switch or a reconnect, or while the machine's host is still being checked.
- **Sending waits** until the selected machine's host has been checked, and sends only a draft written for that machine. This includes Retry, Wait and **Own worktree**. A waiting message is settled by host receipts only from the host that accepted it.
- **Before a switch,** Plait saves the open draft and the machine's tabs, then puts its workspace away. Each machine keeps its own tabs.
- **Drafts from earlier versions** of Plait are copied once to This Mac on the first launch. An earlier version opening the same saved workspace still sees them.

Each machine's saved work is its own file in the desktop state folder, under `desktop-machines/`, and holds up to 8 MiB. Past that, the work stays in memory with a notice. Plait stays open, rather than close a window or quit, until it can save. If the system ends Plait anyway, for example at shutdown, the unsaved work is written whole to `desktop-machines/recovery/`, and the next launch tells you where it is.

To add a remote machine, choose **Add machine…** in the machine menu, the command palette, or **Settings → Machines**. Type the machine: a host name, `you@workstation`, or an alias from `~/.ssh/config`. **Continue** checks it in three steps and shows each one:

1. **Reach it over SSH.** Plait runs `ssh -T -o BatchMode=yes … -- <destination>` with your own SSH keys or agent and never asks for or stores a password. If this fails, the line says which way: no machine by that name, no answer within 15 seconds, your key was refused, or this Mac has not accepted the machine's host key. Each says what to try.
2. **Look for Plait's host.** If the machine has none, **Install Plait on _machine_** installs it: the machine downloads the release's prebuilt host for Linux x86_64 or arm64, with Node and the runtime included, checks it against the signed manifest, and starts it as your user. Nothing is compiled there and nothing uses `sudo`.
3. **Connect.** Plait opens its link to the host and checks that the two can talk.

Under the field, Plait suggests machines it can see from this Mac: the host aliases in your `~/.ssh/config` and the Linux and macOS machines your Tailscale lists, with whether each is online. Click one to type it. The suggestions follow what you type and leave out machines you have already added. Plait reads both on this Mac and sends them nowhere; it follows an `Include` in your SSH configuration only to files inside `~/.ssh`.

When all three pass, the sheet shows the name the machine gives itself, which you can change, and **Switch to _machine_** or **Add without switching**. Nothing is saved before the machine answers, and Escape or **Cancel** saves nothing. If a step fails, what you typed stays and **Retry** runs the checks again.

**Connection options** holds the SSH port and the host's store path, for a machine that needs them. SSH works over Tailscale too: type the machine's Tailscale name. To skip SSH, choose **Tailscale directly** there and give the port (`7419` by default). That needs a Linux host that has authorized your login with `plait-host tailnet allow --me` (and `plait-host tailnet allow-node <name>` for tagged devices) and runs `plait-host serve --tailnet` (or `plait-host install-service --tailnet`). Plait cannot install or update a host it reaches only this way.

Switch machines from the machine menu at the top of the sidebar; it connects in the background, and if connecting fails, Plait stays on the current machine and reports the error. The window remembers its last machine and reconnects at launch without blocking. Each machine row in **Settings → Machines** has a **⋯** button, shown when you point at the row or tab to it. Its menu has **Tint**, which gives the machine a colour of your own: **None** or one of eight swatches. A tinted machine shows its colour beside its name on the row. A tinted machine's chip in the header, its glyph at the top of the sidebar and in the message box, and a thin line along the top of the window take that colour, so two windows on two machines are told apart at a glance. The tint is kept on this device. In the same menu, **Rename…** changes the name Plait shows for a saved machine. **Edit connection…** opens the same sheet with the machine's address, port and store filled in; it runs the same checks and saves only when the machine answers, so a mistyped address never replaces one that works. Both keep the machine's drafts and tabs. **Remove…** forgets a machine locally without affecting its host or threads. For the current machine, **Settings → Machines** also shows the space used by per-thread build caches with a **Clear** control (which asks for confirmation and removes idle thread caches only; active runs keep theirs). Live remote verification against a separate Linux host remains open; see [Remote hosts](REMOTE.md) for transport and Linux service details.

**Manage machines…** opens the saved list in Settings. The menu uses the names you saved. Once connected, the header chip, the message box, the sidebar's machine control and the window title use the name the machine's host reports.

Press **Cmd-Option-J** (Next Thread Needing Me) to open the oldest waiting approval, followed by failures or interruptions, then unread results. Archived threads are excluded. Settings and any available Update sit beside the machine control.

A blue open ring marks an active thread in the sidebar and tabs, and appears
beside the current turn’s state and any tool still running. The ring turns
while work is in progress. It stays still when macOS **System Settings →
Accessibility → Display → Reduce motion** is enabled. If the host disconnects, cached activity stops animating until
the connection returns.

**Each machine's own projects:** Hosts supporting the workspace stream ([HOST.md](HOST.md#workspace)) keep their own opened and hidden projects, worktree ownership, and read/unread state. On this Mac, existing desktop lists import into this Mac's host once. Switching machines shows that machine's projects. Choose **Open project…** (`Cmd-O`) to pick a folder on this Mac, or browse another machine's folders through its host (repositories open in one step; a typed absolute path also works).

**Plain folders:** A folder that is not a Git repository opens too. Threads, approvals, and the file viewer work there; Changes, History, branches, worktrees, and undo need Git and say so. Nothing an agent changes in a plain folder can be undone, and no file is protected as already changed.

## Projects, threads, tabs, and drafts

Opening a repository adds it to the sidebar. Selecting a thread switches its conversation, draft, and Git workspace together. Hover or focus a project row to show **+** for a new thread. Click its **…** or right-click the row to open the project menu there. Escape closes the menu and returns focus. The menu opens **Project settings…**, **Worktrees**, **Linear issues**, or hides the project (its host threads stay intact; use **Show Hidden Projects** in the **Thread** menu or the palette to list them again). Missing folders stay visible as **Missing** with readable history.

Choose **New thread** to open a draft. **Needs you** opens Every thread. Its sidebar count, which is blank when nothing waits, includes unread activity, pending approvals, failures, and interrupted runs, excluding archived threads. **Find anything** opens the palette to search threads and commands. Expand a project to see its threads and their states, or fold it to see its count. **Open project…** is below the list.

**Every thread** shows the current machine’s unarchived threads by project, including threads in folded projects. Its bar counts threads that need a decision or recovery, threads that are working, and finished threads with unread activity. Open it with **Needs you**, `Cmd-Shift-E`, or **Every Thread** in the command palette. Use the arrow keys to move between cards, Home or End to jump to the first or last card, and Enter or a click to open a thread. **Back**, Escape, or the same shortcut returns to the open workspace. Find and New thread are not repeated there: **Find anything** and **New thread** in the sidebar, or `Cmd-K` and `Cmd-N` and their menu items with the sidebar hidden, do the same.

Each thread card shows its title and a state mark. Within a project, approvals come first, then failures and interruptions, finished unread threads, working threads, and everything else. Each group is ordered by most recent update. In the sidebar each thread is one line, with its state word at the right. Hover over it to see its model, harness, and age; **View → Show → Thread Models** puts the model line back under every thread. Every thread's cards show the harness, model, and update age when available. A branch appears when Plait knows the branch of that thread's own Plait-created worktree.

Use **Show or Hide Archived Threads** in the menu or palette. Rename or archive threads from thread actions (the `⋯` button on a thread, or right-click it) or the **Thread** menu; archiving only hides a thread from the default list and never stops an active run. **Cmd-Option-R** renames the open thread and **Cmd-Option-A** archives or unarchives it. The host streams live updates for the newest 200 threads; use **Refresh Threads and Folders** in the **Thread** menu or the palette for older threads and folder state. **Mute or Unmute Thread Alerts** and **Show Hidden Projects** are there too.

Archiving the open thread with **Cmd-Option-A**, **Archive or Unarchive Thread** in the **Thread** menu, or the palette asks "Archive this thread?" first. Return archives; Escape, **Cancel**, or a click outside keeps the thread. Tick **Remember this setting** to stop asking. Archiving from a thread's actions never asks, and neither does unarchiving. To be asked again, set **Settings → Keyboard → Archive shortcut** to **Ask**.

**Mute or Unmute Thread Alerts** toggles alerts (unread markers stay when muted). While Plait is active, alerts for other threads appear as toasts in the upper right (up to three, 8 seconds each). While inactive, a bundled app posts macOS notifications (subject to system permission and Focus).

### Tabs

The sheet opens with the thread title. Hover over a shortened title to read it in full or over the project chip for the checkout path. The branch chip opens **Switch Branch**. As space tightens, the header reserves up to 160 points for the title. The project and branch names shorten in the middle, then the branch disappears, followed by the project. Below a window width of 760 points, both chips are hidden. The sidebar toggle sits beside the window buttons when the sidebar is hidden. Drag empty space in the header or the sidebar’s top strip to move the window.

Choose **Settings → Appearance → Thread tabs → Show** to see the open tabs and the **+** control while viewing a thread. The project and branch then sit below that thread’s message box. Drafts, Worktrees and Linear issues show their own title; Worktrees and Linear issues also have a close button (×) at the right of the header that returns to the tab you were on, as **Cmd-W** does. With either setting, the header names a pending approval, a failure or an interruption. A working thread appears in the header as **Working** only when the end of the conversation is out of view, because you have scrolled up, the panel covers it, or the thread is still loading; otherwise the running mark at the end of the conversation says it. **Toggle Panel** opens or closes the thread’s review panel.

**View → Show** holds **Thread Models**, **Header Chips**, **Diagnostics** (`Cmd-Shift-D`) and **Counts and Hints**, each off by default and remembered on this Mac. A check mark means on, and the command palette (`Cmd-K`) lists each with its state. **Thread Models** shows the model under each thread in the sidebar. **Header Chips** shows the machine and project in the header while the sidebar is open. **Diagnostics** adds a line of render timings at the foot of the sheet and, in Changes, the number of patch lines and how long they took. **Counts and Hints** adds the step count and `no files changed` to a turn's closing line, the node count in the Graph, and the line-number hint under the Changes diff; without it the step count is in the line's hover text, and the hint shows only the first time you open Changes after starting Plait.

- Switch tabs with `Cmd-1`–`Cmd-8` (`Cmd-9` selects the last), `Cmd-Shift-[` / `Cmd-Shift-]`, or **Show All Tabs** (`Cmd-Shift-Backslash`). These shortcuts also work with tabs hidden. Reorder tabs by dragging or with `Control-Shift-Left` / `Control-Shift-Right`.
- Close a tab with `Cmd-W` or middle-click; closing never stops a running thread. Reopen closed tabs (and older nonempty drafts) with `Cmd-Shift-T`. Closing the last tab leaves an empty workspace; pressing `Cmd-W` again (or `Cmd-Shift-W`) closes the window.
- Hiding the tabs preserves their saved order, per-view bookmarks, and unsent drafts.

### Review panel

Open **Toggle Panel** (`Cmd-L`) on a thread. Choose **Changes**, **Files**, or **History** inside the panel. The header's **Toggle Panel** button, `Cmd-L`, or **Conversation** (`Cmd-Shift-1`) closes it and returns focus to the thread. The panel has its own close button only where the header has no panel button, as on Home and in a new thread. New and restored tabs start with the panel closed.

**This turn** shows the selected turn’s recorded diff. **Uncommitted** shows the checkout’s current changes and commit controls. A thread without a recorded turn opens on **Uncommitted**. Use **Cmd-Option-Right** or **Cmd-Option-Left** to move focus between the conversation and panel. Find searches the focused conversation, diff, or file. Both focus shortcuts stay within the panel when it fills the sheet.

Drag the divider to resize the panel. Its width is saved on this device. Double-click the divider to return to half the sheet. **Cmd-Backslash** toggles fill. On sheets narrower than 1020 points the panel fills the sheet automatically.

### Drafts, messaging, and search

`Cmd-N`, `Cmd-T`, and **+** each open a new independent draft tab without creating anything on the host until you send. A draft takes its title from its first nonblank line (up to 120 characters; empty or image-only drafts read **New thread**). Choose its project and harness in the row above the message box, and its model, effort, and approvals or permissions inside the message box. **Discard** deletes the draft and closes its tab; `Escape` only closes an empty draft tab.

Requests appear in bubbles on the right. Replies use the full conversation width. Choose **Settings → Appearance → Turns → Line** for author labels and a line connecting each turn.

During a run:

- Press `Enter` (or `Cmd-Enter`) to queue a **Follow-up** for after the run finishes, or `Option-Enter` to **Steer** the running agent at its next step. Queued items appear above the message box with **Cancel** and **Edit**.
- While a run is active and the draft is empty, the Send button becomes **Stop** (or press `Escape` twice within 1.5 seconds) to stop the run and cancel that thread's queued inputs. Typing into the draft switches the button back to queue the message.
- Type `@` at a word start to insert a checkout file path, `/` at the start of an empty draft for local commands and Pi skills/templates, and `Up`/`Down` on the first line to recall earlier prompts.
- Context usage appears at the right of the message box's settings row when known (marking 75% as high and 90% as nearly full; hover for token counts).
- Press `Cmd-F` to search loaded conversation messages (`Enter`/`Cmd-G` next, `Shift-Enter`/`Cmd-Shift-G` previous, up to 1,000 matches, case-insensitive). Earlier pages load as you scroll to the top or press `Home`/`Cmd-Up`; Find searches loaded messages only and opens a folded turn when it holds the current match.
- Select text within one reply and choose **Quote selection** beside **Copy message** or in the command palette. Plait appends the quote and focuses the unsent draft. An existing draft keeps its caret. In an empty draft, you can type your response on the blank line after the quote.
- While a turn runs, a line under the last message says what it is doing. When the turn ends and the host has a record for it, the closing line says how it ended and the first line goes away; a turn with no record keeps the first line. A conversation's history is mentioned at its top only while it loads, has failed, or has earlier messages to load.
- A group of tool calls shows its latest five calls. Open **earlier steps** to see the rest. Reasoning traces are hidden by default. Turn on **Settings → Appearance → Show reasoning traces** to see them without changing how the agent runs.
- When the host records a finished turn, its visible work folds under one step summary. Open it to read the work in order. Find opens it for the current match. Failed, stopped, and interrupted runs keep their work visible. Turn off **Settings → Appearance → Advanced → Fold finished work** to show the rows individually.
- Earlier finished turns fold to their request line (with age) and closing line. Click a folded request or press `Enter` / `Space` to open it for the life of the tab; the latest turn, active or failed/stopped turns, and the current Find match stay open. Toggle this in **Settings → Appearance → Advanced → Fold earlier turns**.
- Press `Cmd-K` for the command palette (threads, commands with shortcuts, and "New thread with" signed-in models).

### Busy projects and the queue

Only one thread writes a checkout at a time. Sending a new draft in a busy project opens **Project busy**:

- **Own worktree:** Creates a new branch and checkout from `HEAD` beside the main repository and sends the draft there. Uncommitted files are never copied.
- **Wait:** Places the message in the durable checkout queue (up to 32 pending messages and 32 MiB of queued text and images per checkout) to start in order when the checkout is free.
- **Cancel:** Keeps the draft unsent.

An existing thread in a busy checkout offers **Wait** or **Own worktree** (which creates a linked worktree thread from `HEAD` without copying conversation history). You can set **Project settings → New threads → When this project is busy** to **Own worktree** to skip the prompt for new threads, or press `Cmd-Option-N` anytime to create a worktree thread directly.

A host restart marks not-started queued messages as **Held**; choose **Resume** to release held checkout waiters in order (interrupted runs are never replayed). Changing a queued thread's model, thinking level, approvals or permissions, or command policy causes that waiter to fail when its turn arrives and returns its text and images to an empty draft; if the draft is not empty, Plait keeps your draft in place, copies any message text to the clipboard, and attaches any images that fit within the message limits to the draft.

### Images in messages

Paste (`Cmd-V`) or drop PNG or JPEG images onto the message box (format is detected from bytes; TIFF-only clipboard data is refused, and when the clipboard holds both text and an image, text is pasted). Click a conversation thumbnail for a larger view (`Escape` closes it).

- **Limits:** Up to 4 distinct images per message, at most 5 MiB each and 5 MiB combined, up to 8,192 px on either side and 16,777,216 total pixels. Plait never resizes or recompresses originals.
- **States:** **Refused** (limit or format; hover for reason), **Failed** (missing draft original; remove before sending), **Uploading**, **Text only** (selected model rejects images), and **Update host** (requires a protocol 6 host).
- **Retention:** Draft originals stay in the desktop session directory until sent or removed. Sent originals stay in the private host store for its lifetime (never inside your repository or undo records); unused uploads expire after 24 hours.

## Models, providers, agents, and approvals

### Providers and models

The host owns all provider credentials; the desktop never reads or saves them. Open **Settings → Providers** to add:

- **Subscription:** Sign in via browser (on a remote host, paste the returned code or redirect URL into Plait).
- **API key:** Paste once; the key is masked, sent directly to the host, and cleared from the form.
- **Custom server:** Add an OpenAI-compatible base URL, optional key, and model IDs (**Check connection** lists reported models without saving the entered key).

Each provider row keeps its **Sign in** or **API key** button. **Sign out**, **Check**, **Edit** and **Remove** are in the row's **⋯** menu, which shows when you point at the row or tab to it. **Find a provider** appears when the host lists more than eight providers. To read the providers and keys again, use **Reload providers** in the command palette; the page offers it too if the list could not be loaded.

The model picker lists only signed-in models, grouped by provider. A provider's models are listed once you sign in to it; **Settings → Providers** lists every provider and how to sign in. Click a model's star, or press `Cmd-D`, to pin it under **Favorites** at the top of the picker. Favorites work in the Pi, Codex, and Claude Code pickers alike.

Credentials are stored on the host in `~/.pi/agent/auth.json` (mode `0600`) and custom servers in `~/.pi/agent/models.json`. You can also authenticate via the bundled Pi CLI (`/login`) and reload providers without restarting. A key or provider header written as `$NAME` or `${NAME}` in `models.json`, and a built-in provider's key variable such as `OPENAI_API_KEY`, are read from your login shell, as in a new terminal. Plait uses these values only to look up provider keys and does not add them to the environment of Git or its hooks. (Trusted commands, MCP servers, Codex, and Claude Code read your login shell themselves.) Shortly after the host starts, such providers show as signed in, and the model picker updates without a restart; after changing a startup file, reload providers. If the host can't read your shell, **Settings → Providers** says so after a reload, and keys from it may be out of date. Cloud credentials for Amazon Bedrock, Google Vertex, and Azure OpenAI endpoints still need to be in the host's own environment. Changing an endpoint's server forgets its saved key; enter the key again. An endpoint whose credentials are not plain text in `models.json` (a variable, a command, or a sign-in) can only be moved to another server by editing `models.json`. Set the default harness, default model, and default thinking level in **Settings → New threads**; change an open thread's model (`Cmd-Shift-M`) or effort in the message box between runs.

**Thread naming:** In **Settings → New threads → Advanced → Naming model**, choose a
naming model to enable short, task-focused names. This model is separate from
the coding model and works for Pi, Codex, and Claude Code threads. For a local
model, add its OpenAI-compatible endpoint in **Providers**, then select it here.
The address must be reachable from the selected host; `localhost` means that
host, not the desktop.

Naming is off until you choose a model. When enabled, the host sends up to
8,000 characters of the first message text in one extra model call. It sends
no images, files, tools, or later conversation. The coding run does not wait
for the name. A timeout, unavailable model, or full naming queue leaves the
prompt-based title in place; no other provider is used. Existing conversations
and names you set yourself stay unchanged. Turn **Automatic names** off to stop
new naming calls and cancel pending ones. These settings belong to the host,
so naming continues when the desktop closes.

### Agents (Pi, Codex, Claude Code)

- **Pi** (built in): Uses Plait's approvals and per-project command policy. Pi threads load your user-level `AGENTS.md`, Pi skills, and prompt templates (listed in **Project settings** and offered via `/`). Pi also supports configured stdio and anonymous or header-key HTTP **MCP servers**: toggle servers per project in **Project settings → MCP servers**. Project-defined entries in `.pi/mcp.json` start disabled as **Needs review** and bind to their exact definition (changing the file disables them as **Changed**). MCP browser OAuth and named CLIs are planned.
- **Codex** and **Claude Code:** Configured in **Settings → New threads**, under **Agent harnesses**. Plait runs your own installed `codex` or `claude` binary (from login `PATH` or an executable you choose under **Advanced**) with its own sign-in, configuration, instructions, and MCP servers. Without one, **Install** puts the tested version in the host's own folder, and **Sign in** runs the CLI's sign-in from the app.
  - **Claude Code one-time setup:** Plait does not bundle Anthropic's Agent SDK. On first use, Claude Code reads **Needs setup**. To start setup, click **Set up** in **Settings → New threads**, choose **Claude Code** in a new thread's harness list, or run **Set up Claude Code threads** from the command palette. Plait downloads the single pinned SDK tarball from npm, verifies its checksum, and stores it beside the host database. The harness list and the palette open **Settings → New threads**, which shows progress and any failure. When Claude Code is ready, choose it for the new thread.

### Approvals and command safety

![A thread waiting for approval to run cargo test in the command sandbox](images/approval.png)

- **Pi threads:** Set **Approvals** to **Ask each time** or **Automatic** in **Settings → New threads**, or override it per thread in the message box. With **Ask each time**, every file edit and command waits for your decision in an approval card drawn in the message box's place (**Allow once** `Cmd-Option-Y`, **Deny once** `Cmd-Option-period`, acting only when the card is visible in conversation). The card asks the question, gives the host's summary first, then the exact call. A call that is only a plain one-line command is shown as the command; any other call is shown as the host sent it. Nothing is folded behind a control, but a long call scrolls inside its box. Choose **Reply instead** below the card to show the message box beneath it for that approval; any unsent draft stays intact while the box is hidden and after the approval is answered. In both modes, Pi's file tools refuse to modify pre-existing dirty files.
  - **Command policy** (**Project settings → Commands**): **Trusted** (default) runs commands as your user with network and full checkout access. On macOS, **Sandboxed** runs commands offline with read-only checkout access and a private per-thread cache (sandboxed projects always ask approval before MCP tool calls, though an enabled local MCP server still runs as a local process). Archiving a thread removes its private build cache once no run or command in it is active (and unarchiving recreates it on demand); across threads, the host caps idle build caches at the smaller of 20 GB or 10% of the store volume's free space, evicting the oldest-used idle caches first. Linux hosts support trusted commands only; Linux command sandboxing is planned ([LINUX-SANDBOX.md](LINUX-SANDBOX.md)).
- **Codex and Claude Code threads:** Use the harness's own permission modes (defaults in **Settings → New threads**, per-thread under **Permissions**):
  - **Codex:** `Read only`, `Ask`, `Approve for me`, `Full access` (default). Mode changes apply on the next turn.
  - **Claude Code:** `Ask`, `Accept edits`, `Plan`, `Auto` (default), `Bypass`. Mode changes apply immediately.
  - Harness permission requests appear as one-shot Plait approval cards. Plait's pre-existing dirty-file guard does not block Codex or Claude Code edits (approval cards list dirty paths as a warning). If the harness's own configuration overrides the chosen mode, an amber notice inside the message box says so.

## Changes, History, Files, and Worktrees

![The Changes view with four staged files and the diff of src/client.rs, ready to commit](images/changes.png)

Git operations run on the machine that owns the checkout. On a remote machine, that machine's host executes every Git read and write (`git_read` / `git_write`) using its own Git configuration, hooks, and credentials (your Mac's SSH agent is not forwarded). On this Mac, refreshing Git status and opening an uncached file also go through this Mac's host, so a failure there can come from the host, not only the desktop ([Host-first Plait](HOST-FIRST.md)). All Git reads are hardened (no optional locks, external diff, textconv, or filters); explicit writes run under the checkout lease and are refused while a thread is writing there.

In a thread header, **Commit…** (drawn as an outline) opens **Changes → Uncommitted** and focuses the commit message. It is not drawn while that panel is open, because the panel's own **Commit** button is there; it returns with the panel closed or on another tab. Stage and commit from that panel. With a clean working tree, the header offers **Publish** for an unpublished branch, **Push** for outgoing commits, or **Pull** for a fast-forward update. Hover over a disabled action to read its blocker. An up-to-date branch has no header Git action.

- **Changes** (`Cmd-Shift-2`): Stage or unstage files or individual `@@` hunks, **Stage all** (when something is unstaged) / **Unstage all** (when something is staged), or **Mark resolved** on merge conflicts. **Discard…** / **Discard hunk…** (or **Delete…** for untracked files) asks for confirmation and saves the exact bytes in the repository's Git object store so **Undo** can restore them until your next Git action. If the file changed after the discard, Undo leaves your newer edit alone and says so. Press `Cmd-Shift-C` to open Changes and focus the commit message. With changes staged and a one-line message entered, click **Commit**, or press Return or `Cmd-Shift-C` while the message field is focused. Hooks and filters run as configured. Use **Fetch**, **Push** (or **Publish** when no upstream exists), and fast-forward **Pull** (no merge, rebase, amend, or force push). Click the branch name (`Cmd-Shift-B`) to switch or create local branches. Click or Shift-click diff line numbers and choose **Ask about this** to append a quoted line reference to your draft. Joined to the top of the message box, a toggleable **Changed files** strip (closed at first, expanding up to six rows before scrolling) tracks uncommitted files edited by the thread's file tools and opens them in Changes. Markdown paths open the checkout file in Files.
- **History** (`Cmd-Y`): Lists commits on the current branch, newest first, 100 at a time, with message and first-parent patch. The branch is named in the header, or under the message box in a narrow window; where neither names it, such as a panel that fills a narrow window, History names it itself.
- **Files** (`Cmd-P`): Read-only syntax-highlighted viewer rooted strictly inside the checkout (no symlinks; files over 8 MiB, binary, or non-UTF-8 are described instead). The header shows the file's name and folder and an **Editor** button; hover over the name for its line count and size. **Find** (`Cmd-F`, up to 1,000 matches), **Open File…** (`Cmd-P`), and **Show in Finder** (File menu or `Cmd-K`) are on their keys and in the menus and palette, not in the header. Files reloads changed files on focus, status refresh, or tab return.
  Markdown files (`.md` and `.markdown`) open in **Rendered**. Choose **Source** to read the highlighted file. The viewer remembers the choice for each file. **Metadata** expands frontmatter, **Outline** jumps to headings, and **Find** searches the displayed document text. Follow local links to open another checkout file or heading. **Check Links**, in the File menu and the command palette (`Cmd-K`) while a rendered document is open, lists local files and headings that could not be found. Remote images appear as links.
- **External handoffs** (this Mac only): **Open in Editor** (`Cmd-Option-E`, or `Cmd-K`) opens the active file in Files or Changes at its current/picked line (Changes has no button for it); **Show in Finder** (File menu or palette) reveals it; **Open Terminal Here** (`Cmd-Option-T`) opens the checkout folder. Configure them in **Settings → Editor** using macOS's default app/Terminal or a single-line custom command with `{file}`, `{line}`, and `{project}` placeholders. Custom commands do not run through a shell (`$`, `~`, and globs stay literal), so pass full executable paths for binaries outside `/usr/bin` and `/bin`.

### Worktrees

![The Worktrees tab with four branches, thread states, storage sizes, and the selected checkout's removal details](images/worktrees.png)

Open a project's **Worktrees** tab from its sidebar menu, **File → Worktrees**, the command palette, or the worktree control in a thread’s message box. The graph draws the main checkout's branch as the trunk and each worktree as a lane (capped at 300 commits), showing thread state, uncommitted and unpushed counts, commits kept only there, and each lane's size (walks stop at 50,000 entries or 250 ms and show **over** when clipped). Hover over a lane's size to see source against build output, and over the word under the selected lane's name (**Removable**, or why not) to see its counts, its build output, and whether the build cache was warm or cold. **Refresh Git Status** (`Cmd-R`, or the palette) reads the worktrees again.

Host-owned worktrees are created on `plait/<uuid-prefix>` branches under `<main-repo>.worktrees/` from a captured `HEAD`. Nothing is removed automatically: select a lane and choose **Remove** to confirm (**Remove if pushed**, or **Keep local commits only** when only unpushed/unknown upstream state blocks removal). Active work, uncommitted changes, unapproved ignored files, and detached-HEAD commits block removal. Branches, thread history, and private caches remain.

**Build output seeding** (macOS only; Linux worktrees start cold): In **Project settings → Advanced → Build output**, approve reproducible ignored directories (for example `target` or `node_modules`) to clone copy-on-write from an idle main checkout seed into new worktrees. Approve only reproducible output you are willing to remove with a worktree (everything inside an approved directory is cloned and excluded from removal blocks). Choose **Skip** during creation to start cold.

## Turn records, review, and undo

With a protocol 5+ host, the host snapshots your checkout before and after every run—across all harnesses and permission modes, including files written by commands—into a private Git store kept for 30 days. If the before-record fails, the run does not start.

A closing line says how the turn ended, and for a failed turn what went wrong. **Undo** is always drawn on the latest turn. On an earlier turn it appears when you point at the line or Tab to it, and it can be reached with Tab even when it is not drawn. Expand the file count and select a recorded filename or **Review** on a closing line to open that turn in **Changes**. Markdown filenames open the current checkout file. Choose **Review** for the recorded version. Its recorded diff remains available even if the file was later committed, edited, or deleted. **Latest** returns to the newest turn. Undo and Redo use the same safeguards as the closing line.

### Undo a run

Click **Undo** on a run's closing line or press `Cmd-Option-U` (**Thread → Undo Last Turn**) in the visible conversation. Without a confirmation dialog, the host restores file contents, executable bits, and symlinks from the before-record and switches the line to **Undone** with **Redo**. Steering messages share their run's undo; queued follow-ups get their own.

If any file changed after the run ended, Undo changes nothing and opens **Changed since this turn**, offering **Undo the rest** (restoring only unchanged paths) or **Cancel**. Undo does not restore Git history (`HEAD moved`), other file permissions, extended attributes, hard links, empty directories, or effects outside the checkout. Ignored directories, nested repositories, and submodules are not recorded. A record marked **After restart** may include edits made while the host was down.

## Linear

- **Sign in:** Open **Settings → Providers**, find **Linear** below the providers, and paste a Linear personal API key (read access is enough to browse). The host verifies the key with Linear, stores it privately (`0600`) on that host, and never returns it to the desktop. Use **Replace key** or **Sign out…** anytime (sign-out removes the key, cached issues, and project links while preserving local thread-to-issue labels).
- **Link a project:** Open **Project settings → Linear** and select a team (Linear caps team listings at 50).
- Offline browsing uses data cached for the current Linear sign-in. After switching accounts, connect to Linear to load the new account’s teams.
- **Browse and start threads:** Open **Linear issues** from the project's sidebar menu, **File → Linear Issues**, or the command palette. Browse 50 issues at a time (up to 500) with **Active**, **Assigned to me**, **Backlog**, **Completed**, and **All** filters, search by title/number, or paste an exact identifier (such as `PLA-142`) or issue URL. Details show the description and comments as formatted text (headings, lists, code and quotes) and fall back to the host's cached copy when offline. The **⋯** button at the top of an issue opens a menu with **Edit** (when the host can write) and **Open in Linear**; the issue's labels show when you point at it or tab into it. **Refresh issues** is in the command palette; the view shows its own **Refresh** only when the list could not be loaded. Links show where they point and are not opened from the issue. PNG and JPEG images uploaded to Linear are read through the host and shown in the description; other images are shown in Linear.
- **Start thread** opens a new draft filled with the issue's identifier, title, URL, and description (up to 4,000 characters) and records a local host link once sent; **Add to thread…** appends the reference to an existing thread's draft. Nothing is sent or written to Linear automatically.
- **Change status:** Choose **Status** in an issue's details to move it to another state of its team. The move happens only when you choose a state, and the host records it before sending it. If the reply is lost, **Try again** returns the saved outcome instead of moving the issue twice. If Linear may have applied it but did not say, Plait says so and does not send it again; check the issue in Linear. A host without durable Linear writes shows the status without the menu.
- **New issue and Edit:** **New issue** in the Issues tab and **Edit** in an issue's **⋯** menu open a title and a Markdown description. Enter in the title moves to the description, Enter there starts a new line, and Cmd-Enter or **Save** saves; nothing is sent before that. Edit starts from the issue's exact text as Linear stores it; an issue too long to edit without losing text says to edit it in Linear. Unsaved text is kept, also across quitting Plait and switching projects, until you save it or press **Discard**. Each form keeps one request ID, written to disk with its text before Save sends anything, so saving again after a lost reply or a crash returns what happened instead of creating a second issue. While a save is in flight the form is read-only; if it fails, your text is still there. A new issue's draft keeps the team it was written for, and says so if the project's linked team changed. Writing needs a Linear key with write access.
- **Concurrent edits:** Before saving an edit, Plait checks when Linear last changed the issue. If it changed since you opened the editor, Plait stops and shows Linear's version above your draft. Linear can still accept another edit between that check and the save, and Plait can overwrite it without seeing it. After Linear accepts the save, the host refreshes the issue once and compares the fields you sent. If they differ, Plait says someone else may have changed the issue and shows the refreshed version above your draft. Choose **Keep editing mine** to continue from that version or **Discard mine** to drop your draft. If Plait cannot verify the text, it tells you the save went through and keeps your draft. The refresh only shows what Linear returned at that moment.
- Live verification against Linear's API remains open.

## Automations

An automation is a thread that the host runs on a schedule. The app does not need to be open. Once you have one, each automation appears under **Automations** in the sidebar, below **Projects**, with a card that shows its thread's state, its schedule and next run, and its latest run. The full design is in [Automations](AUTOMATIONS.md).

- **Make one:** Choose **New automation…** from the command palette, click it in the Automations section once that shows, or choose **Make automation from this thread** from a thread's ⋯ menu or the command palette to start from its project, harness, model and last message. In a Pi thread you can also ask for something to happen on a schedule: Pi drafts it, and **Review and create…** opens the form filled in. The form's header names the machine the automation will live on. **Create and run once now** also starts one run as soon as the automation is set up and opens its thread, so you can watch what a run does.
- **Name:** the name is suggested from the first sentence of the instructions until you type your own.
- **Where it works:** **Its own worktree** gives the automation a worktree of the project you choose, so your checkout is never touched; **In place** runs in a plain folder and changes it directly. An automation never commits or pushes. Review its changes in Changes or the Worktrees tab.
- **When:** once, hourly, daily at a time, on weekdays at a time, or weekly on chosen days, in a time zone that defaults to this Mac's. The time, date and time zone are chosen from lists you can search, and each list also takes a typed value such as `07:45`. Before you create it, the form shows the schedule in words and its next three run times in that time zone. A one-time schedule whose time has passed says it would not run.
- **Each run is a turn** in the automation's one thread, so the agent sees what it did last time. You can type in the thread between runs. A finished run marks the thread unread; a run that needs an approval, fails or is interrupted shows in **Needs you**.
- **Controls:** **Run now**, **Pause** and **Resume**, **Edit…** and **Delete…**, from the **⋯** button on the card (or a right-click); **Run now** and **Pause** are also at the top of the automation's thread, which says when the next run is, or that it is paused. **Edit this automation…**, **Delete this automation…** and **Refresh automations** are in the command palette. The card's mark and word are its thread's, so a run that is working, waiting for you, or finished unread looks as it does on a thread card; `Started` on the third line means the host accepted the run. Edit can change everything except where it works and its harness; the schedule continues from the moment you save.
- **Runs:** at the top of an automation's thread, **Runs** lists each time it was due, newest first, in the automation's time zone: `Started`, `Skipped`, `Missed`, `Paused` or `Failed`, with the reason. In a Git project a run that started also says how its turn ended. Click a run to scroll to its message when that message is loaded.
- **Missed runs:** a run cannot start while the host is down or the Mac is asleep. When the host comes back, the latest missed run starts once if it is still inside the catch-up window (30 minutes for hourly schedules, 12 hours otherwise). Under **Options** in the form you can choose **Skip it**, so a missed run never starts late, or a window of your own. Older ones are recorded as missed, never run in a burst. A run that falls due while the previous one is still working or waiting for you is skipped. Runs never overlap.
- **What a run may do:** saving an automation is consent to its scheduled runs exactly as shown. Pi runs use the **Approvals** chosen in the form (**Automatic** unless you change it) with the project's command policy. Codex and Claude Code runs use the mode the automation names, under their own rules: Plait's approvals and command policy do not cover them. Scheduled runs never commit, push or change settings. If the project or folder is moved or deleted, the automation pauses and says why until you fix it and press **Resume**.

## Settings

![The sample thread in Plait Light](images/conversation-light.png)

Press `Cmd-comma` (or **Plait → Settings…**) for application Settings, and open **Project settings…** from any project's sidebar **…** menu, **File → Project Settings…**, or the command palette. Opening Project settings from a sidebar project menu targets that project without switching the active thread underneath. Press `Escape`, **Done**, or click outside to close.

- **Application tabs:** Settings has six pages. **New threads** (default harness, model, thinking, Pi approvals; the agents that can run a thread, with their install, sign-in, and default modes; and automatic thread naming), **Providers** (subscriptions, API keys, custom servers, and the Linear API key), **Machines** (This Mac, remote hosts, and host updates over SSH), **Keyboard** (record, search, and reset shortcuts; each row's **⋯** menu has **Clear** and **Reset**, and the one by the search field has **Reset all shortcuts**; see [SHORTCUTS.md](SHORTCUTS.md)), **Editor** (file and terminal handoffs), and **Appearance** (light/dark/follow macOS, **Stillwater Deep** default dark, **Stillwater**, **Plait Dark**, **Stillwater Light** default light, **Plait Light**, bundled Base16 schemes, **Thread tabs**, **Turns**, and **Show reasoning traces**). Each page that has settings you rarely change ends with **Advanced**, which starts closed every time Settings opens. Under it: on **New threads**, the naming model and each agent's executable (**Choose…**, **Enter path…**, **Use PATH**); on **Machines**, build caches; on **Appearance**, custom `.yaml` Base16 files in `~/Library/Application Support/Plait/themes/`, **Interface font** choosing bundled **Plex Sans** or **System**, monospaced **Code font** defaulting to SF Mono or any installed monospaced family such as `Menlo`, **Code size** from 12 to 14 points defaulting to 12, **Fold earlier turns**, and **Fold finished work**. One line at the foot of every page gives the desktop build, the host's protocol while it is connected, **Third-party notices**, and **Check for Updates**; it says more only when an update is found or a check fails. The line naming the connected machine shows only when the host is not connected, with **Reconnect** and the recovery guide. Whether the changed files show above the message box is **View → Toggle Changed Files**.
- **Project settings:** **Commands** (Trusted vs Sandboxed), **MCP servers** and any problems with your Pi setup, **New threads** (busy-project behavior), and the **Linear** team link. **Advanced** starts closed every time the page opens; under it are **Build output** directories and the Pi agent's instructions, skills, and prompt templates (each row's **Open folder** shows when you point at it or tab to it). **Refresh agent setup** is in the command palette. Worktrees are in **File → Worktrees** and the project's sidebar menu.

Preferences live in `~/Library/Application Support/Plait/desktop.json`. Custom Base16 themes automatically adjust low-contrast text and accents for readability.

## Recovery and troubleshooting

- **If the host restarts during a run:** Plait never loses what was already saved, and never repeats work behind your back.
  - **Kept:** every thread, its conversation up to the last saved event, its model and settings, your drafts and images, queued messages, and turn records for Undo. A record started before the restart is marked **After restart**, because edits made while the host was down can be in it.
  - **Stopped:** a run that was in progress, including one waiting for your approval, ends as **Interrupted**. Commands it started are stopped with it, unless a command deliberately detached itself. Plait does not run the model again or replay commands on its own; send a message to continue from the saved conversation.
  - **Held:** queued messages that had not started stay in the queue as **Held** until you choose **Resume**.
  - **When it happens:** updates wait until no thread is running or awaiting approval, so an update never interrupts a run. A restart mid-run happens only if the host crashes, the Mac restarts, or you stop the host yourself.
  - **Runs that keep going through a restart** are not part of v0.1.0. Detached Pi runners are built behind `PLAIT_DETACHED_RUNNERS=1` and off by default; they are unverified, cover Pi only, and can't use provider keys from your login shell. Their future is decided after v0.1.0 ([#201](https://github.com/mostlyheath/plait/issues/201)).
- **Workspace and draft recovery:** Under `~/Library/Application Support/Plait/`, Plait saves each machine’s unsent drafts, image references, and pending submission IDs in `session/desktop-machines/<machine-id>.json`. These files are private, unencrypted JSON. Each machine file can hold up to 8 MiB. If it grows too large to save, keep Plait open and shorten or send drafts. Reopening restores saved tabs and drafts without sending anything. **Retry safely** reuses the original request ID to prevent duplicate submissions.
  To back up your workspace and drafts, copy the entire `session/` folder, including `desktop.json`, all files in `desktop-machines/`, and the draft images. If a session file is damaged, close duplicate Plait windows and keep a backup before attempting recovery.
- **Host will not connect:** Click **Reconnect** once. On this Mac, inspect the installed host and its last startup record without stopping running work:

```sh
build_id=$(/usr/bin/plutil -extract build_id raw -o - \
  "$HOME/Library/Application Support/Plait/Host/installed.json")
"$HOME/Library/Application Support/Plait/Host/releases/$build_id/bin/plait-host" status
/usr/bin/plutil -p "$HOME/.local/share/plait/startup.json"
```

Do not delete `~/.local/share/plait` to clear an error.

- **Stop unconfirmed:** If Plait cannot confirm that a stopped run's or Git command's processes exited (including after a host restart or a lingering Git hook/credential helper), the checkout header shows **Stop unconfirmed** and blocks new runs and Git writes there. Check for lingering processes using that folder, then click **Stop unconfirmed** and choose **Stop processes** (offered when Plait can verify the surviving Git process group) or **Confirm stopped** after verifying they have exited.
- **Isolated development instances:** Set absolute paths for `PLAIT_HOST_STORE`, `PLAIT_DESKTOP_STATE_DIR`, and `PLAIT_DESKTOP_PREFERENCES_FILE` together so test instances do not share state with your daily install.
