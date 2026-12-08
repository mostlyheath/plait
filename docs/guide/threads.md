# Projects, threads, tabs, and drafts

Opening a repository adds it to the sidebar. Selecting a thread switches its conversation, draft, and Git workspace together.

- Hover or focus a project row to show **+** for a new thread.
- Click its **…** or right-click the row to open the project menu there. Escape closes the menu and returns focus.
- The menu opens **Project settings…**, **Worktrees**, **Linear issues**, or hides the project (its host threads stay intact; use **Show Hidden Projects** in the **Thread** menu or the palette to list them again).
- Missing folders stay visible as **Missing** with readable history.

Choose **New thread** to open a draft.

- **Needs you** opens Every thread. Its sidebar count, which is blank when nothing waits, includes unread activity, pending approvals, failures, and interrupted runs, excluding archived threads.
- **Find anything** opens the palette to search threads and commands.
- Expand a project to see its threads and their states, or fold it to see its count.
- **Open project…** is below the list.

Right-click a thread or open its **⋯** menu and choose **Pin to** followed by the project name.
Pins stay at the top of that project in the order you pinned them, even when
the project is folded. The count shows how many threads the fold hides.
A pinned thread shows a small pin in place of its age.
Choose **Unpin**, or press **Cmd-Shift-P** to toggle the open thread’s pin.
Pins follow the host across windows and Macs. Archiving a thread clears its pin.

**Every thread** shows the current machine’s unarchived threads by project, including threads in folded projects. Its bar counts threads that need a decision or recovery, threads that are working, and finished threads with unread activity.

- Open it with **Needs you**, `Cmd-Shift-E`, or **Every Thread** in the command palette.
- Use the arrow keys to move between cards, Home or End to jump to the first or last card, and Enter or a click to open a thread.
- **Back**, Escape, or the same shortcut returns to the open workspace.
- Find and New thread are not repeated there: **Find anything** and **New thread** in the sidebar, or `Cmd-K` and `Cmd-N` and their menu items with the sidebar hidden, do the same.

- Each thread card shows its title and a state mark.
- Among unpinned sidebar threads and in Every thread, approvals come first, then failures and interruptions, finished unread threads, working threads, and everything else. Each group is ordered by most recent update.
- In the sidebar each thread is one line, with its state word at the right. Hover over it to see its model, harness, and age; **View → Show → Thread Models** puts the model line back under every thread.
- Every thread's cards show the harness, model, and update age when available.
- A branch appears when Plait knows the branch of that thread's own Plait-created worktree.

- Use **Show or Hide Archived Threads** in the menu or palette.
- Rename or archive threads from thread actions (the `⋯` button on a thread, or right-click it) or the **Thread** menu; archiving hides a thread from the default list, clears its pin, and keeps an active run going.
- **Cmd-Option-R** renames the open thread and **Cmd-Option-A** archives or unarchives it.
- The host streams live updates for the 200 threads with the most recent activity or pin changes; use **Refresh Threads and Folders** in the **Thread** menu or the palette for older threads and folder state.
- **Mute or Unmute Thread Alerts** and **Show Hidden Projects** are there too.

Archiving the open thread with **Cmd-Option-A**, **Archive or Unarchive Thread** in the **Thread** menu, or the palette asks "Archive this thread?" first.

- Return archives; Escape, **Cancel**, or a click outside keeps the thread.
- Tick **Remember this setting** to stop asking.
- Archiving from a thread's actions never asks, and neither does unarchiving.
- To be asked again, set **Settings → Keyboard → Archive shortcut** to **Ask**.

**Mute or Unmute Thread Alerts** toggles alerts (unread markers stay when muted). While Plait is active, alerts for other threads appear as toasts in the upper right (up to three, 8 seconds each). While inactive, a bundled app posts macOS notifications (subject to system permission and Focus).

## Tabs

The sheet opens with the thread title.

- Hover over a shortened title to read it in full or over the project chip for the checkout path.
- The branch chip opens **Switch Branch**.
- As space tightens, the header reserves up to 160 points for the title. The project and branch names shorten in the middle, then the branch disappears, followed by the project. Below a window width of 760 points, the project and branch are hidden and the machine chip stays.
- The sidebar toggle sits beside the window buttons when the sidebar is hidden.
- Drag empty space in the header or the sidebar’s top strip to move the window.

Choose **Settings → Appearance → Thread tabs → Show** to see the open tabs and the **+** control while viewing a thread. The machine then leads that thread's message box settings row, and the project and branch sit below the box.

- Drafts, Worktrees and Linear issues show their own title; Worktrees and Linear issues also have a close button (×) at the right of the header that returns to the tab you were on, as **Cmd-W** does.
- With either setting, the header names a pending approval, a failure or an interruption.
- A working thread appears in the header as **Working** only when the end of the conversation is out of view, because you have scrolled up, the panel covers it, or the thread is still loading; otherwise the running mark at the end of the conversation says it.
- **Toggle Panel** opens or closes the thread’s review panel.

- **View → Show** holds **Thread Models**, **Header Chips**, **Diagnostics** (`Cmd-Shift-D`) and **Counts and Hints**, each off by default and remembered on this Mac. A check mark means on, and the command palette (`Cmd-K`) lists each with its state.
  - **Thread Models** shows the model under each thread in the sidebar.
  - **Header Chips** shows the project in the header while the sidebar is open. The machine chip is always shown.
  - **Diagnostics** adds a line of render timings at the foot of the sheet and, in Changes, the number of patch lines and how long they took.
  - **Counts and Hints** adds the step count and `no files changed` to a turn's closing line, the node count in the Graph, and the line-number hint under the Changes diff; without it the step count is in the line's hover text, and the hint shows only the first time you open Changes after starting Plait.

- Switch tabs with `Cmd-1`–`Cmd-8` (`Cmd-9` selects the last), `Cmd-Shift-[` / `Cmd-Shift-]`, or **Show All Tabs** (`Cmd-Shift-Backslash`). These shortcuts also work with tabs hidden. Reorder tabs by dragging or with `Control-Shift-Left` / `Control-Shift-Right`.
- Close a tab with `Cmd-W` or middle-click; closing never stops a running thread. Reopen closed tabs (and older nonempty drafts) with `Cmd-Shift-T`. Closing the last tab leaves an empty workspace; pressing `Cmd-W` again (or `Cmd-Shift-W`) closes the window.
- Hiding the tabs preserves their saved order, per-view bookmarks, and unsent drafts.

## Review panel

Open **Toggle Panel** (`Cmd-L`) on a thread. Choose **Changes**, **Files**, or **History** inside the panel. The header's **Toggle Panel** button, `Cmd-L`, or **Conversation** (`Cmd-Shift-1`) closes it and returns focus to the thread. The panel has its own close button only where the header has no panel button, as on Home and in a new thread. New and restored tabs start with the panel closed.

- **This turn** shows the selected turn’s recorded diff.
- **Uncommitted** shows the checkout’s current changes and commit controls.
- A thread without a recorded turn opens on **Uncommitted**.
- Use **Cmd-Option-Right** or **Cmd-Option-Left** to move focus between the conversation and panel.
- Find searches the focused conversation, diff, or file.
- Both focus shortcuts stay within the panel when it fills the sheet.

Drag the divider to resize the panel. Its width is saved on this device. Double-click the divider to return to half the sheet. **Cmd-Backslash** toggles fill. On sheets narrower than 1020 points the panel fills the sheet automatically.

## Drafts, messaging, and search

- `Cmd-N`, `Cmd-T`, and **+** each open a new independent draft tab without creating anything on the host until you send.
- A draft takes its title from its first nonblank line (up to 120 characters; empty or image-only drafts read **New thread**).
- Choose its project and harness in the row above the message box, and its model, effort, and approvals or permissions inside the message box.
- **Discard** deletes the draft and closes its tab; `Escape` only closes an empty draft tab.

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

### Agents started by Claude Code

Claude Code can start agents and leave commands running in the background.
The agent views are read-only: Plait shows only what the harness reports, and
does not start, steer, or stop an agent or a background command.

- **At the call:** An agent’s row takes the place of the tool call that
  started it. Select the row to read what the agent was asked, its latest
  steps, and its result or the harness’s ending note. An agent started by
  another agent appears under its parent. A finished turn folds these rows
  with the rest of its work.
- **The state line:** While agents run, the line reads `1 agent working` or
  `N agents working`. With no agent running but background commands running,
  it reads `1 command running` or `N commands running`. Select the line to
  list the turn’s agents. Select an entry to open that agent in the `Agents`
  tab. When the end of the conversation is out of view, the header’s
  `Working` control gives the same words and list.
- **The thread card:** While agents run, the card shows `1 agent` or
  `N agents`. When it counts only background commands, it shows `1 command`
  or `N commands`. A thread state word takes that place when there is one.
  Select the count, or press Right Arrow on the focused card, to open up to
  six agent lines, with `N more` when the host counted more. Left Arrow
  closes the list. Plait remembers open cards for each machine on this
  device.
- **The `Agents` tab:** It follows History in the panel while the thread has
  agents. It lists agents from all turns, newest turn first, with an agent
  started by another under its parent. Select a row to read what it was
  asked, its latest steps, and its result or ending note. A command shows
  only its command line. **View → Show Agents** and the command palette open
  the tab. It holds no transcript or command output.

A still blue dot means starting or running, a coral dot means failed, and a
hollow dot means paused or ended. `Failed`, `Stopped`, and `Paused` are the
only state words. An agent whose end was not reported also has a hollow dot
and no state word; its hover text says `No end was reported`. While an agent
runs, its row can show its latest reported step. Once it has ended, the row
can show the elapsed time the harness reported.

An agent of another harness that Claude Code starts from a shell appears
only as a command. When the command’s program is that harness’s own, the row
shows that harness’s mark and name. Plait sees no steps, tokens, or model for
it. A command wrapped in a script stays a command.

## Busy projects and the queue

Only one thread writes a checkout at a time. Sending a new draft in a busy project opens **Project busy**:

- **Own worktree:** Creates a new branch and checkout from `HEAD` beside the main repository and sends the draft there. Uncommitted files are never copied.
- **Wait:** Places the message in the durable checkout queue (up to 32 pending messages and 32 MiB of queued text and images per checkout) to start in order when the checkout is free.
- **Cancel:** Keeps the draft unsent.

An existing thread in a busy checkout offers **Wait** or **Own worktree** (which creates a linked worktree thread from `HEAD` without copying conversation history). You can set **Project settings → New threads → When this project is busy** to **Own worktree** to skip the prompt for new threads, or press `Cmd-Option-N` anytime to create a worktree thread directly.

A host restart marks not-started queued messages as **Held**; choose **Resume** to release held checkout waiters in order (interrupted runs are never replayed).

- Changing a queued thread's model, thinking level, approvals or permissions, or command policy causes that waiter to fail when its turn arrives and returns its text and images to an empty draft.
  - If the draft is not empty, Plait keeps your draft in place, copies any message text to the clipboard, and attaches any images that fit within the message limits to the draft.

## Images in messages

Paste (`Cmd-V`) or drop PNG or JPEG images onto the message box (format is detected from bytes; TIFF-only clipboard data is refused, and when the clipboard holds both text and an image, text is pasted). Click a conversation thumbnail for a larger view (`Escape` closes it).

- **Limits:** Up to 4 distinct images per message, at most 5 MiB each and 5 MiB combined, up to 8,192 px on either side and 16,777,216 total pixels. Plait never resizes or recompresses originals.
- **States:** **Refused** (limit or format; hover for reason), **Failed** (missing draft original; remove before sending), **Uploading**, **Text only** (selected model rejects images), and **Update host** (requires a protocol 6 host).
- **Retention:** Draft originals stay in the desktop session directory until sent or removed. Sent originals stay in the private host store for its lifetime (never inside your repository or undo records); unused uploads expire after 24 hours.
