# Plait desktop design

Plait is a native tool for working with coding agents. Design for clear
execution state, informed approvals, keyboard access, and review of real
changes. Use original application design and the [contribution rules](CONTRIBUTING.md#originality-and-licenses).
Show only data the host or client actually has; test scenes may inject sample
state. Do not imply that an action ran or succeeded without evidence.

Product rules live in [PRODUCT.md](PRODUCT.md) and agreed scope in the
[roadmap](docs/ROADMAP.md). This page says how the app looks and behaves, and
in what order the design is built. Each part carries one of four marks:

- **Built** — in the app today. Keep it working.
- **Planned** — presentation only. It needs no change to the protocol, to
  state the host stores, to permissions, or to Git writes. Each planned part
  names the step of the [build order](#build-order) that builds it. Until
  that step merges, the app keeps the part listed under
  [Built today, to be replaced](#built-today-to-be-replaced).
- **Needs agreement** — needs a product or contract decision first. Do not
  build it, and do not show a placeholder or disabled control for it.
- **Direction** — where Plait is heading. Not specified enough to build.

Sizes are in points. Example names (`forecast`, `studio`, `main`) are samples.

The rules for drawing, the color roles, the button kinds, the marks, and the
words Plait shares with Sidelit are also kept in
[Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md).
Change a shared rule there first, then here. Where this page and that one
differ, [Shared with Sidelit](#shared-with-sidelit) lists the difference.

## What makes it Plait

Three things hold in every view. A change that breaks one is the wrong change.

1. **One set of marks.** A thread's state is a mark and a word, and they are
   the same mark and word on its sidebar card, its tab, its card in Every
   thread, and the header: a turning ring while it works, sand when it waits
   for the person, coral when it failed, mint when it finished and has not
   been read. The header's `Working` pill is the one exception: it shows only
   while the end of the conversation, where the running mark is, is out of view. A turn is a ring where a request starts and a filled node where
   the turn closes; where turns are drawn [on the line](#turns-on-the-line--planned-step-19),
   that line and those marks are the only connector.
2. **Proof you can take back.** Every finished turn ends with what the host
   recorded: its steps, the files it changed, check results where checks
   exist, and Undo. The same record appears on the turn's closing line and in
   the panel's Changes tab. Never describe a turn in words the host did not
   report.
3. **Yours.** Fonts and sizes, theme, how turns are drawn, keys, and panel
   sizes belong to the person and stay on the device. Names on screen are the
   person's real machines, projects, and branches.

## Rules for drawing

These replace the earlier rules "no decorative animation" and "avoid
decorative gradients, shadows, and cards". They hold for built and planned
parts alike once [step 11](#11-tokens-and-controls) merges.

- **Two grounds.** The window is the navigation fill. The content is one
  sheet on it, in the background fill, with its own corners. The sidebar sits
  directly on the navigation fill. Do not rule the window into boxes: use the
  step between the two grounds, then a hairline, and only then an outline.
- **Four tones of text.** Emphasis, main, secondary, and hint, each clearly
  dimmer than the one before ([contrast bands](#text-and-surfaces)). A fifth,
  faint, is for decoration and disabled controls only and never carries
  information by itself. A screen in which every label has the same tone is
  wrong: decide what the person reads first and dim the rest.
- **One emphasised action.** A view has at most one primary button: the
  action the person most likely came for (Send, Allow once, Commit, the
  header's Git step, New thread in Every thread). Everything else is a
  standard or quiet button. A button looks like a button: it has a fill or an
  outline at rest, or gains one on hover. Text that only looks like a label
  is not a control.
- **Controls answer.** Hover changes the fill at once, with no fade in.
  Pressing dims the control until release. Keyboard focus draws the focus
  outline. A disabled control is dimmed and says why in hover text.
- **Elevation means floating.** A shadow marks something that floats above
  the content and will go away: a menu, a picker, the palette, a modal, a
  toast, the focused card in Every thread. The message box is the one
  resting element with a shadow, because the conversation scrolls under it.
  The approval in its place uses the floating shadow. Nothing else has a
  shadow. No gradients except in supplied brand artwork.
- **Motion is feedback.** Nothing moves for decoration. The only motion that
  repeats is the running mark. Other motion, where a step adds it, answers
  an action of the person, lasts 200 ms at most, never delays the action,
  and is skipped under Reduce Motion. Layout does not animate until
  [step 26](#26-motion-measured) has measured its cost.
- **Whole boxes.** A box has an outline on all four sides or none. One side
  of a box never carries colour or meaning: no bar down the left of a row, a
  code block, or reasoning. A selected row is a deeper fill and stronger text,
  with a whole outline where the fill is close to the surface under it.
  Nested text is indented and dimmer. Only a Markdown blockquote keeps a line
  on its left: 1 point, in the border role, 12 of padding, muted text. A line
  between two panes is a divider, and a drop marker stands on its own;
  neither is a box's border. A tool's input and output sit in a box in the
  panel fill, with no outline.
- **Colour is state.** Mint, blue, violet, sand, and coral carry state and
  code. Chrome is neutral. A state always has a word or a mark beside its
  colour.
- **Say it once.** A thread's state appears once in each region. Do not
  repeat in the header what the sidebar card already says about another
  thread, and do not add a second place that counts the same thing.

## Window

```
┌───────────────┬─────────────────────────────────────────────────┐
│ ● ● ●      ▯  │ title  project  branch       state  ±  Push     │ 46
│ New thread    ├──────────────────────────────┬──────────────────┤
│ Needs you   2 │                              │ Changes Files …  │ 36
│ Find anything │ conversation, capped at 760  │                  │
│               │                              │ panel            │
│ forecast      │                              │                  │
│ ┌───────────┐ │ ┌ 2 files changed +69 −5 ──┐ │                  │
│ │ thread    │ │ │ message box              │ │                  │
│ └───────────┘ │ └──────────────────────────┘ │                  │
│ studio  ⚙     │                              │                  │
└───────────────┴──────────────────────────────┴──────────────────┘
     288                    the sheet: 8 from the top, right, bottom
```

The window has two regions and no bar that spans it: the **sidebar** on the
navigation fill, and the **sheet**, which holds one **header**, the
conversation with its message box, and the **panel** when it is open. There
is no tab row above the header, no workspace bar, and no status line.

| Region | Size |
| --- | --- |
| Sidebar | 288 wide; drags 200–480; 236 when the window is under 760 wide |
| Sidebar top strip | 44 high; holds the traffic lights and the sidebar toggle |
| Sheet | 8 from the window's top, right, and bottom edges; 12 corners; 1 outline in the border role |
| Header | 46 high, inside the sheet, hairline below |
| Conversation, message box, settings content | capped at 760 wide |
| Panel | half the sheet's width at first; no narrower than 360; leaves the conversation at least 420; drags from its inner edge |
| Panel tab row | 36 high |
| Sidebar action rows and foot rows | 30 high |
| List rows in the panel and settings | 28 high |

- **Sidebar hidden.** The sheet fills the window, with no margin and square
  corners. The header starts 84 from the left to clear the traffic lights (8
  in full screen) and gains the sidebar toggle.
- **Narrow.** When the sheet is under 1020 wide, an open panel covers the
  conversation and one close control returns to it: the header's panel toggle
  (`Cmd-L`), or the panel's own `×` where the header has none. When the window is under
  760 wide, the header drops the project and branch.
- **Dragging the window.** The sidebar's top strip and any empty part of the
  header move the window. Double-click follows the system setting.
- **Corners.** Children do not clip to the sheet's corners. A child that
  reaches a corner of the sheet (the panel at the right, the header at the
  top) either has no fill of its own or takes the same radius on that corner.

Keep project, checkout, and thread context visible at every width. The
window uses one machine at a time; its name is at the top of the sidebar, and
the header and the message box name it too ([step 28](#28-name-the-machine)),
so it stays on screen while the sidebar is hidden.

## Built today, to be replaced

The app draws these until the named step merges. The [guide](docs/GUIDE.md)
describes their controls.

| Part | Today | Replaced by |
| --- | --- | --- |
| Tab row | 40 high across the window: traffic lights, sidebar toggle, thread tabs with a state word, overflow list, New tab | [Header](#header--planned-step-16), step 16 |
| Workspace bar | 36 high: `project / machine · branch`, the view switcher (`Conversation`, `Changes N`, `History`, `Files`), the `Chat │ Work` switch, the This turn toggle | Header, step 16; its views move into the [panel](#panel--planned-step-15), step 15 |
| Status line | 26 high across the window: machine, counts, `Next:`, Update, Settings | [Sidebar foot](#foot--planned-step-14), step 14 |
| Sidebar rows | 28-high rows on one vertical line, a 7-point node per thread, state word or age at the right; a `Needs me` row that filters the list | [Thread cards](#thread-cards), step 17; [Every thread](#every-thread--planned-step-18), step 18 |
| This turn | 280-wide panel beside the conversation (220–560), only when the window is wider than 1150 | Panel, step 15 |
| Work view | The thread at 420 beside up to four panes (`Changes`, `History`, `Files`), entered by the `Chat │ Work` switch; needs 800 of width | Panel, step 15; removed in step 24 |
| Requests and replies | `You` and `Plait` labels on the line; requests in a raised panel | [Bubbles](#bubbles--planned-step-19) by default, step 19; the line stays as a setting |
| Tool calls | One row each; five or more in a row fold to `N steps · 3 read, 2 edit` | [Folded work](#folded-work--planned-step-20), step 20 |
| Approval | A card above the message box | [In the message box's place](#approval--planned-step-21), step 21 |
| Changed files | A collapsible card above the message box | [A strip joined to it](#changed-files-strip--planned-step-21), step 21 |

## Sidebar

On the navigation fill, with 8 of padding and no border at its right edge.
Top to bottom: the top strip, three action rows, the project groups, `Open
project…`, and the foot.

### Top strip and action rows — Planned (step 14)

The top strip is 44 high. The traffic lights sit where they sit today; the
sidebar toggle is at the strip's right end. The rest of the strip moves the
window.

Three rows, 30 high, 7 corners, 13.5-point secondary text, a 16-point glyph
at the left, and the key hint at the right shown only while the row is
hovered or focused:

- `New thread` — mint plus glyph. Opens a draft, as built.
- `Needs you` — the count at the right in sand and medium weight: threads on
  this machine for which `needs_attention` holds, leaving out archived
  threads. At zero, a hint-tone `0`. Until step 18 it turns the needs-me
  filter on and off as today and shows selected while on. From step 18 it
  opens and closes [Every thread](#every-thread--planned-step-18).
- `Find anything` — search glyph. Opens the palette, as built.

### Project groups — Planned (step 17)

One group per project, 12 apart.

- **Label row**, 26 high: fold chevron in the faint tone, the project's name
  in 11-point medium hint text, the thread count when folded, and at the
  right, shown on hover or focus, `New thread in <project>` and the project
  menu (as built: Open project, Worktrees, Linear issues, Project settings…,
  Remove from sidebar). A missing folder keeps its `Missing` tag in sand.
- **Threads**, as cards, 2 apart. Within a project, threads that need the
  person come first (waiting for approval, then failed or interrupted, then
  finished and unread), then working threads, then the rest by last update,
  newest first.

### Thread cards

A card is one thread. 7 corners; 7 top, 9 sides, 8 bottom of padding; lines 3
apart. The second and third lines are indented 15, under the title.

```
● Retry rate-limited forecast requests       Approve
   ⑂ retry-429
   ◇ Model name                                   6m
```

| Line | Left | Right |
| --- | --- | --- |
| 1 | The state mark, then the title in 12-point medium emphasis text, truncated | The state word in 11-point medium, in the state's colour, when the thread needs the person or waits in the queue |
| 2 | A branch glyph and the branch in the code font, 11-point hint text. Drawn only when the client knows the thread's own branch: a thread in a worktree Plait created | — |
| 3 | The harness mark at 11 and the model's name as the model picker shows it, 11-point hint text. Drawn only under Thread Models; otherwise the model, harness and age are in the card's hover text. A card for a thread on another machine keeps the line, without the model, for that machine's name | The age of the last update, in the code font and the hint tone |

State mark and word, by thread state (`ThreadRowState`):

| State | Mark | Title | Word |
| --- | --- | --- | --- |
| Working | running mark, blue | emphasis | — |
| Waiting for approval | 7-point dot, sand | emphasis | `Approve`, sand |
| Failed | dot, coral | emphasis | `Failed`, coral |
| Interrupted | dot, sand | emphasis | `Interrupted`, sand |
| Waiting in the checkout queue | hollow dot, hint | secondary, regular weight | the queue's label, hint |
| Finished, unread | dot, mint | emphasis | `Done`, mint |
| Anything else | hollow dot, faint | secondary, regular weight | — |

- Selected: the selection fill and a 1-point inner outline in the control
  outline role. Hover: the hover fill, at once.
- A line with no data is not drawn. Never draw a branch the client inferred,
  a count of zero, or an elapsed time the host did not report.
- Keep, as built: rename in place, the `Archived` tag, the thread menu
  (`thread-actions` and right-click: Rename thread…, Archive or Unarchive,
  the worktree items), draft rows, hover text, and the accessible name,
  which states the thread's state and unread activity in words.
- Cards have different heights, so the list is a measured, virtualized list,
  not a list of uniform rows.

More on a card (the branch of every thread, change totals, elapsed time,
what the agent is doing) [needs agreement](#thread-summary-additions). The
agents a thread starts are [built](#on-the-threads-card--built-step-59).

### Foot — Planned (step 14)

Below the groups: `Open project…`, 30 high, in hint text with its key hint;
then a hairline; then one row, 30 high:

- The machine: a dot and its name, mint when connected, `Connecting…`, or
  `Offline` with a sand dot. It opens the machine menu the status line holds
  today. The window title still names a remote machine. Step 29 moved this
  control to the [top of the sidebar](#switcher-at-the-top--built-step-29).
- `Update`, a standard button, only when an update is available.
- The Settings control, an icon button, at the right.

The optional diagnostics line stays at the bottom of the sheet.

## Header — Planned (step 16)

One row, 46 high, at the top of the sheet: 16 of padding at the left, 10 at
the right, 8 between items. Left to right:

1. With the sidebar hidden: the traffic-light inset, then the sidebar toggle.
2. **The thread.** One of two forms, chosen in Settings → Appearance →
   `Thread tabs` (`Hide`, the default, or `Show`):
   - *Title.* The thread's title in 14-point semibold emphasis text,
     truncated, with the full title in hover text. Then two chips, 22 high,
     6 corners, hover fill, 11-point secondary text with a 12-point glyph:
     the project, and the branch (with the worktree glyph when the thread has
     its own worktree; it opens Switch Branch, as the branch control does
     today). Hover text on the project chip gives the full checkout path.
   - *Tabs.* The tab strip as built (order, drag to reorder, overflow list,
     New tab, close control, bookmarks), drawn as pills 30 high with 7
     corners in place of the title and chips. A tab shows its state mark and
     title and no state word; the active tab has the selection fill and a
     1-point outline. The project and branch chips move to a row under the
     message box.
3. Flexible space, which moves the window.
4. **State**, only when the open thread is working, waits for the person, or
   failed: a pill 20 high, fully rounded, 11-point medium, in the state's
   colour on a 14% tint of it, with the state mark and word (`Working`,
   `Needs approval`, `Failed`, `Interrupted`).
5. **Panel toggle.** A quiet button with the changes glyph and the thread's
   uncommitted totals (`+69 −5`) when the client has them, the glyph alone
   when it does not. Selected while the panel is open. Hover text: `Toggle
   Panel` and its key.
6. **Git step** — [step 22](#22-git-step).

Hiding the tabs changes only what is drawn. The tab model, its saved order,
its keys (New Tab, Close Tab, Reopen, Next and Previous Tab, Cmd-1 to 9), and
the tab list all work as built; closing the open tab shows the one before it.

Content that is not a thread (Worktrees, Linear issues, a draft) shows its
own title in the title form and has no state, panel toggle, or Git step.
Worktrees and Linear issues also show a close button at the right of the
header: with thread tabs hidden they have no sidebar row to return from, and
closing shows the tab before, as Cmd-W does.

While [Every thread](#every-thread--planned-step-18) is open the header is
its bar instead.

## Conversation

A column capped at 760, centred in the space beside the panel, with 28 of
padding above, 24 at the sides, and 12 below. Reading text is 14.5 on a
23-point line. Preserve selection, copy, links, Find, and scroll position
when history loads. Do not invent durations or outcomes.

How a request and a reply are drawn is the person's choice, in Settings →
Appearance → `Turns`: `Bubbles` (the default) or `On the line`.

### Bubbles — Planned (step 19)

- **A request** is a bubble at the right: at most 84% of the column wide,
  the raised fill, a 1-point outline in the control outline role, 12 corners
  with 4 at the bottom right, 10 by 14 of padding, emphasis text. No author
  label. Attached images sit inside it, above the text.
- **A reply** is plain text at the full width of the column, with no fill,
  no label, and no mark. `Copy message` appears at its top right on hover or
  focus, as built.
- Turns are 22 apart; the parts of a turn (request, work, reply, closing
  line) are 14 apart.
- The accessible name of each still says who wrote it.

### Turns on the line — Planned (step 19)

The built drawing, kept as the other setting: `You` and `Plait` labels, the
request in a raised panel at full width, a 9-point ring on the line at each
request, and a 7-point filled node where the turn closes. The line is 1 wide
in the control outline role, 12 from the column's left edge. Restyle it with
the tokens; change nothing else.

### Work — Built

Reasoning and tool calls are single rows, 26 high, 12-point: a 13-point glyph
or the running mark, the verb, the target in the code font, and facts
(`+66`, `40 lines`, `Failed`). A row opens in place to its detail. In a group
of tool calls, the latest five stay visible and earlier ones fold to `N earlier
steps`. Reasoning rows are hidden unless Show reasoning traces is on. The state line under a running turn says what
the host reports (`Thinking…`, `Writing…`, `Running tools…`, `Waiting for the
model…`) beside the running mark.

### Folded work — Planned (step 20)

When a turn finished, everything between its request and its final reply
(reasoning, tool calls, and any replies in between) folds into one row:

```
›  9 steps · 3 read, 2 edit, 1 command
```

- 28 high, 12-point hint text, a chevron that turns when open. It reads the
  host's steps as the group label does today; it gives a duration only once
  the host [reports one](#turn-timing).
- Opening it shows the rows in order, indented 16, with no line beside them.
  It opens in place and keeps the activated row
  where it is on screen.
- Fold only a turn whose outcome is `Finished`. A turn that failed, was
  stopped, or was interrupted keeps its work open, so the person sees where
  it stopped. A running turn is never folded.
- A turn with no rows before its final reply has no such row.
- The current Find match opens the fold that holds it. A fold the person
  opened stays open while the tab is open.
- Opening the work shows the latest five calls per request. Open the earlier
  steps to see the rest. [Folded earlier turns](#earlier-turns-fold--built)
  fold a whole turn.
- Settings → Appearance → Advanced has `Fold finished work`, on by default.

### Closing line — Planned (step 20)

A recorded turn closes with one line, 12-point, at least 30 high, which
wraps when the column is narrow:

```
✓ Finished · 9 steps    3 files +146 −12                Undo   Review
```

1. A check glyph in mint and `Finished` in medium emphasis text; or `Failed`
   (alert glyph, coral), `Stopped` or `Interrupted` (sand), `Undone` (hint).
   The word comes from the record's outcome and state, on every closed turn.
2. The host-reported steps in hint text, drawn under Counts and Hints; they
   are always in the line's hover text and accessible name.
3. `N files` with the record's totals, a quiet control that opens the list
   of paths under the line: one row per path, 28 high, with the change
   letter (`A` mint, `M` blue, `D` coral, the word in the accessible name),
   the file name in the code font, its folder in hint text, and `+N −N` when
   the record has them. Activating a row opens that file's recorded diff in
   the panel. When the record lists more paths than are loaded, say how many
   more. With no paths: `no files changed`, drawn under Counts and Hints.
4. At the right, `Undo` or `Redo` as a quiet button, drawn at rest on the
   latest turn and, on an earlier turn, on hover or focus of the line (its
   place is kept, and it is in the Tab order either way), with the availability,
   refusal words, and conflict steps built today; then `Review`, a standard
   button that opens the panel on Changes for this turn.

In Bubbles the line has a hairline above it. On the line it starts at the
closing node, as built. Recorded diffs remain distinct from current Git
changes and do not offer file or hunk writes. Older hosts keep their line.

### Earlier turns fold — Built

A turn before the latest folds to its request's first line and its closing
line, by the rules built today: never the latest turn, a turn that is
running, failed, stopped, interrupted, or waiting for approval, a turn
holding the current Find match, or a turn the person opened. In Bubbles the
folded turn is one row, 32 high, 7 corners, 12-point hint text: a chevron,
the first line of the request, and at the right `N files +a −r`. On the line
it is drawn as built. `Fold earlier turns` stays in Settings → Appearance → Advanced.

## Message box

Capped at 760 and centred under the conversation, with 6 above, 24 at the
sides, and 18 below. The machine leads the box's settings row. Under the box
in an open thread, the project and branch chips appear only where the header
does not name them: with thread tabs, both; in a window under 760 wide, the
project and branch. With the sidebar open and Header Chips off, the box
leaves out the project and keeps the branch. The machine is not repeated
under the box. Suggestions keep focus in the draft. Keep IME composition
from submitting and preserve unsent revisions.

### Box — Built, restyled in step 21

One raised box: the panel fill, a 1-point outline in the control outline
role, 12 corners, and the box shadow. With focus inside, the outline takes
the hint tone and a 3-point ring in the focus colour at 13% surrounds it.
Inside, two rows:

1. The draft, at 14.5 on a 21-point line; at least 42 high and at most 200,
   then it scrolls. Placeholder, in hint text: `Write a message · @ files ·
   / commands`. Attachments sit above the draft as built.
2. The settings row, 12-point secondary text, each control 24 high with 6
   corners and the hover fill on hover: the harness mark and model, effort,
   and approval mode (or the harness's own permission mode), each opening
   the picker it opens today; then, at the right, context use when the host
   reports it at or above the sand level (hover and the model's description
   say it below that), and Send. `Full access` is drawn in sand. Lock reasons,
   notices, and the note that a run is using a different approval mode stay
   as built. Keep the row on one line. Shorten labels when space is tight
   and keep Send or Stop visible.

Send is the primary button: 28 square, 8 corners. With nothing to send it is
disabled. While a run is active and the draft is empty it is Stop, in coral.
Keys are as built: Enter sends or queues, Option-Enter steers, Escape twice
stops.

Queued and pending messages stay above the draft as built, as rows 28 high
with the hover fill: the mode tag, the text, Edit, and Cancel.

### Changed files strip — Planned (step 21)

The changed-files card becomes a strip joined to the top of the message box:
inset 10 from the box's sides, 12 corners at the top only, the navigation
fill, a 1-point outline in the border role. Closed, it is one row 28 high in
11-point hint text: a chevron, `N files changed`, the totals, and at the
right the file names in the code font, truncated. The totals and names are in
the hint tone; the strip lists only uncommitted files, so it does not say so. Open, it lists
up to six rows before scrolling, each like a row of the closing line's list;
activating one opens that file in the panel's Changes tab on `Uncommitted`.
Its data, its refresh, and `Changed files above the message box` in
Settings → Appearance stay as built.

### Approval — Planned (step 21)

A thread waiting for approval shows the approval where the message box is,
and the message box is not drawn. It is the one thing on screen that waits
for the person, so it is the heaviest thing on screen:

- 12 corners, the panel fill, a 1-point outline in sand at 55%, a 4-point
  ring in sand at 12%, and the floating shadow; 14 of padding, parts 10
  apart.
- A sand dot and the question in 13.5-point semibold: `Run this command?`
  or `Make this edit?`, by the approval's kind. Nothing at the right: the
  card is the one place the wait is said (step 42).
- The host's summary, in 12-point text, then the exact call in the code
  font, in a box with the navigation fill, a border, and 7 corners; then the
  risk in sand and the dirty or protected paths, in 12-point secondary text,
  with the words built today.
- `Allow once`, the primary button, with its key hint; at the far right,
  `Deny once`, a quiet button, with its key hint. The same choices, keys
  (`approval.allow_once`, `approval.deny_once`), availability checks, and
  repeat guard as built. No other choice is added.
- Under the card, `Reply instead`, a quiet button, draws the message box
  below the card for this approval. The draft is never lost by hiding the
  box: the box keeps its state while it is not drawn.

Queued messages and notices stay above the card.

## Panel — Planned (step 15)

The panel holds what the thread changed and where it works. It opens at the
right of the sheet, beside the conversation, on the navigation fill, with a
hairline at its inner edge. It replaces This turn, the workspace bar's view
switcher, and Work view.

```
┌──────────────────────────────────────────────┐
│ Changes 3   Files   History              ✕   │ 36
├──────────────────────────────────────────────┤
│ This turn│Uncommitted   3 files +69 −5   ↗   │ 40
│ a.rs +66   b.rs +2 −5   c.rs +1              │
│ diff                                         │
└──────────────────────────────────────────────┘
```

- **Opening and closing.** The header's panel toggle, which also closes it at
  every width (the panel has its own `×` only where the header has no toggle);
  Toggle Panel
  (`view.toggle_inspector`, Cmd-L); `Review` and a file on a closing line; a
  row of the changed-files strip; and the Changes, History, and Files
  actions, which open the panel on that tab. The Conversation action closes
  it. The panel is closed when a tab is first shown.
- **Width.** Half the sheet's width at first; drag from the inner edge (a
  hairline with a 6-point drag area; double-click returns to half). Never
  narrower than 360, and never leaving the conversation under 420. The
  width is a device preference.
- **Fill.** Fill Panel (`view.toggle_work`, Cmd-Backslash) makes the panel
  cover the conversation and back. When the sheet is under 1020 wide the
  panel always fills.
- **Tab row.** 36 high: `Changes` with the count of uncommitted files,
  `Files`, `History`, each 26 high with 6 corners; the open tab has the
  selection fill and a 1-point outline. At the right, the close control, only where the header has no panel toggle ([step 43](#43-header-and-the-panels-frame)).
  List no tab that is not built.
- **Changes.**
  - A bar, 40 high: the `This turn │ Uncommitted` switch. The uncommitted
    file count is the tab's number and the `+A −R` totals are the header
    toggle's (the bar says the totals itself only when no thread is selected,
    so there is no toggle); the editor handoff is the key and the palette
    ([step 47](#47-changes-panel-and-commit-box)). On `This turn`, the bar
    also says the turn's own count and totals, and which turn (`This turn` or `Earlier turn`, its age, its state word)
    and holds `Undo` or `Redo` and, for an earlier turn, `Latest`: the
    record This turn shows today.
  - A row of file chips (name and counts; the selected chip uses the
    selection fill); it wraps to two rows, then scrolls.
  - The diff of the selected file, as built: gutter marks, faint tints, and
    line numbers. On `This turn` it is the recorded diff of the latest turn,
    or of the turn chosen in the conversation, and offers no writes. Its
    loading, unavailable, limited, binary, and older-host states stay as
    built.
  - On `Uncommitted` only: a row 32 high with the `Unstaged │ Staged`
    switch at the left (only for a file with both sides) and, at the right,
    `Stage file` or `Unstage file` as a standard button and `Discard…` as
    plain text that turns coral under the pointer or focus; hunk
    actions on the diff as built; and the commit bar fixed at the bottom
    (the sync row, the message, and `Commit`, which is the primary button
    when a commit is possible).
  - With no recorded turn (a new thread, a plain folder, an older host) the
    tab opens on `Uncommitted`.
  - Timings (`9 patch lines · 19 ms`) show only with diagnostics on.
- **Files** and **History** follow the rules of the views of the same name,
  drawn at panel width: Files is the read-only viewer, its header holding the
  name, the folder, and `Editor`, with Open File…, Find, and Show in Finder on
  their keys, menus, and the palette; History is the commit list above the
  selected commit's patch.
- **Keys and focus.** Find acts on the panel when focus is in it, otherwise
  on the conversation. Focus Next Pane and Focus Previous Pane
  (`pane.next`, `pane.previous`) move between the conversation and the
  panel. Tab order runs conversation, message box, panel.
- **Memory.** A tab keeps whether its panel is open, the open panel tab, the
  scope, and the selected file while the window is open. Tabs restored at
  launch open with the panel closed until the host stores panel state,
  which [needs agreement](#more-in-the-panel).

## Every thread — Planned (step 18)

Every thread on this machine at once, so the person can see what is running
and what needs them without asking. It opens from `Needs you` in the sidebar
and from Every Thread (`view.overview`, Cmd-Shift-E), and takes the whole
sheet. Escape, `Back`, or the same row or key returns to the thread that was
open.

```
┌───────────────────────────────────────────────────────────────┐
│ Every thread  2 need you  3 working  1 to review    New thread │ 46
├───────────────────────────────────────────────────────────────┤
│ forecast  ~/code/forecast                                      │
│ ┌ ● Needs approval   6m ┐ ┌ ◌ Working           ┐ ┌ ○ 3h     ┐ │
│ │ Retry rate-limited…   │ │ Add a search page   │ │ Explain… │ │
│ │ ◇ Model  ⑂ retry-429  │ │ ◇ Model             │ │ ◇ Model  │ │
│ └───────────────────────┘ └─────────────────────┘ └──────────┘ │
└───────────────────────────────────────────────────────────────┘
```

- **Bar**, in the header's place: `Every thread` in 14-point semibold; then
  one pill per count that is not zero, in the state's colour (`N need you`
  in sand: waiting for approval, failed, and interrupted; `N working` in
  blue; `N to review` in mint: finished and unread); flexible space; `Find`
  with its key hint; `New thread`, the primary button; `Back` with its key
  hint.
- **Body.** One section per project, 14 apart: a label row 26 high with the
  project's name in 12-point semibold secondary text, its path in 11-point
  hint text in the code font, and `New thread in <project>` at the right;
  then a grid of cards, as many columns as fit at 290 or wider, 10 apart.
  Threads are in the sidebar's order. Archived threads are left out.
- **Card.** 12 corners, the panel fill, a 1-point outline in the border
  role. A thread waiting for approval has its outline in sand at 45%. A
  thread that is neither working nor needing the person has no fill.
  - Top row, 11-point: the state mark and the state word in medium weight
    and the state's colour (`Working`, `Needs approval`, `Failed`,
    `Interrupted`, `Finished`, or `Idle` in hint text); at the right, the
    age of the last update in the code font.
  - The title, 13.5-point semibold emphasis text on a 19-point line, at most
    two lines.
  - A foot, behind a hairline, in 11-point hint text: the harness mark, the
    model's name, and the thread's own branch when the client knows it.
- **Focus.** One card has focus: the outline takes the hint tone, the fill
  becomes the raised fill, and it gains the floating shadow. Focus starts on
  the thread that was open. Arrow keys move by row and column; Enter or a
  click opens the thread and closes Every thread; Home and End go to the
  first and last card.
- **Empty.** With no threads: `No threads yet` and `New thread`.
- Cards update as thread state changes. Nothing here needs a request per
  thread: it reads the thread list the sidebar reads.

Answering an approval from a card, what an agent is doing now, and change
totals [need agreement](#thread-summary-additions).

## Machines — Planned (steps 28 to 30 and 34 to 36)

Agreed on 2026-12-01 after a review of the machine menu, the add-machine
form, and how a window names its machine. A machine is named by what its
host reports. This Mac is named by its host name, with `This Mac` beside it
in hint text where there is room. One machine has one name everywhere.

### Naming the machine — Built (step 28)

- **Header.** A machine chip is the first chip, before the project: the
  machine glyph and the machine's name, in main text on the hover fill, so
  it reads before the project and branch. Hover text gives the name, `This
  Mac` or how it is reached, and its state. It opens the machine menu. When
  the window is under 760 wide the header drops the project and branch and
  keeps the machine. The chip is always first, with the sidebar open or
  closed ([step 55](#55-the-machine-inside-the-thread)); Header Chips now
  controls the project chip only. The chip keeps its own width, up to 150,
  while the project and branch shorten beside it.
- **Message box.** The settings row starts with the machine: its glyph and
  name in main text on the tint's fill, or the hover fill when untinted. In a
  thread it is a label. In a draft with more than one saved machine it is the
  picker of [step 36](#36-every-machine-in-one-sidebar); otherwise it is a
  label. When the row is tight it shortens to the glyph before any control
  shortens.
- **Window title.** `Plait — <machine>` on every machine, this Mac included.

### Switcher at the top — Built (step 29)

The machine control is at the top of the sidebar, under the top strip and
above `New thread`: one row, 30 high, drawn as a standard button at the
sidebar's width. Left to right: the state dot (mint when connected, sand
when offline, the running mark while connecting), the machine glyph, the
name in emphasis text, a hint in hint text, and a chevron at the right. It
opens the machine menu below it. The foot keeps `Update` and Settings.

- **Name.** The name the header's chip uses, so the two always agree.
- **Hint.** Connected, how the machine is reached: `This Mac`, `SSH`, or
  `Tailscale`. With several machines listed, it reads `All machines`, and
  hover gives the connection details. Not connected, the state in words instead, `Connecting…` or
  `Offline`, so the state is never told by the dot's colour alone. While
  the window moves to another machine, `→ <that machine>…`. A window named
  `This Mac` omits the repeated reach when listing only its own threads.
- **Menu.** It opens 4 under the control, at the control's left edge, at
  least 320 wide, and no taller than the room under it. A press on the
  control while the menu is open closes it.

### Tint — Built (step 30)

A person may give a machine a tint in Settings → Machines: `None`, the
default, or one of eight swatches. It is a device preference kept with the
machine entry. A tinted machine draws its header chip, its switcher glyph,
and its message-box chip in the tint, the chips on a 13% fill of it. No line
is drawn along the window's edge.

This is the one exception to "colour is state": the tint is the person's
own mark for a machine, off until they choose it. The swatches are not the
state colours and keep 3:1 or more on Navigation, Background, and Raised in
the dark and light defaults. Sidebar thread rows use the tint for the
machine glyph when listing several machines.

- **Swatches.** Orange, Clay, Olive, Lime, Teal, Slate, Purple, and Stone.
  Each has a lighter colour for dark grounds and a deeper one for light
  grounds. Half are muted, because the saturated hues left free by the five
  state colours are too few for eight.

  | Swatch | On dark | On light |
  | --- | --- | --- |
  | Orange | `#ed905a` | `#aa470e` |
  | Clay | `#bf8f7d` | `#84513e` |
  | Olive | `#bab86d` | `#6a671b` |
  | Lime | `#95ce64` | `#44741b` |
  | Teal | `#51b8aa` | `#0c7a5e` |
  | Slate | `#95a3bb` | `#506a7c` |
  | Purple | `#c594f0` | `#98389f` |
  | Stone | `#b1aaa0` | `#70685c` |

- **Other themes.** In a theme whose grounds a swatch does not reach 3:1
  on, the swatch is moved toward that theme's emphasis text until it does.
- **Chips.** The glyph and the fill take the tint on the header chip and the
  message-box chip. The name stays in the chip's text colour, so it reads as
  well as it does untinted.
- **Settings.** In each machine's `⋯` menu, this Mac included: `Tint: None`
  and the eight swatches as named items, each with its swatch, the chosen one
  marked (step 50). A tinted machine shows its swatch beside its name, and
  its address line ends with the swatch's name. The choice is saved at once.
- **Saved as** the swatch's name on the machine's entry, and left out when
  there is none. A file saved before tints, or naming a swatch this build
  does not know, loads with no tint for that machine.
- **Whose tint.** The window's machine's. Another saved machine's tint
  marks only its row in Settings until the window moves to it.

### Add a machine — Built (step 34)

`Add machine…` opens a sheet over the window, from the machine menu, the
command palette and Settings → Machines. It asks one thing: the machine, as
a name, `user@host`, or an SSH alias. `Continue` then runs these in order
and shows each as a line with its state:

1. **Reach it over SSH.** A refusal says which: no machine by that name, no
   answer, the key was refused, or its host key is not accepted yet, each
   with what to try. A machine that does not answer is given up on after 15
   seconds.
2. **Look for Plait's host.** When it is missing, the line offers `Install
   Plait on <machine>`, with what the install does, as built. A machine no
   host is published for says so and offers nothing.
3. **Connect.** The host's protocol is checked as built.

A line's mark is the running mark while it runs, a mint check when it
passed, a sand dot when it needs the person, a coral dot when it failed,
and a hollow dot before its turn. A failed line turns coral and says what
to try in secondary text below.

When all three pass, the sheet shows the name the machine gives itself
(`uname -n`, without its domain), which the person may change, and `Switch
to <machine>` (the primary button) or `Add without switching`. Switching
uses the link the third check opened. Nothing is saved before the machine
answers. A failed step keeps what was typed and offers `Retry`; editing
what was typed forgets the checks made for it. Return in a field presses
the primary button; Escape closes the sheet and saves nothing.

- `Connection options`, closed at first, holds `Connect over`: `SSH`, with
  the SSH port and the store path, or `Tailscale directly`, with its port.
  A machine reached directly over Tailscale has two checks, reach and
  connect, because Plait cannot look for or install a host that way.
- Opened from Settings, the sheet takes Settings' place and Settings
  returns when it closes.

Recorded while building:

- A saved machine has one transport, as before. The agreed text had `Also
  connect directly over Tailscale` as an addition to SSH; an entry that
  holds both would change how every link is made, and SSH already works
  over Tailscale by the machine's Tailscale name. The sheet says so under
  `Connect over`.
- The name comes from the machine itself over SSH, since the host's status
  reply carries none. Over Tailscale directly it is the first label of what
  was typed.

Below the field, until the checks start, the sheet suggests up to six
machines as small buttons, each a name in main text and where it came from
in hint text: `build  SSH config`, `studio  Tailscale · macOS · online`.
Choosing one types it. They follow what is typed: names that start with it
first, then names that hold it; a user typed before `@` is kept. A saved
machine, and a name typed in full, are not suggested. With nothing to
suggest the row is not drawn.

- **SSH aliases** are the `Host` names in `~/.ssh/config` that are plain
  names, not patterns. `Include` is followed only to files inside `~/.ssh`,
  checked after links are resolved, with `*` and `?` honoured in the file
  name. At most 16 files of 256 KiB, four levels deep, and 128 names are
  read.
- **Tailscale machines** come from `tailscale status --json`, run from the
  Tailscale app or the command line on this Mac and stopped after three
  seconds. Only Linux and macOS machines are listed, online first, each by
  the first label of its tailnet name, which SSH resolves on the tailnet. A
  direct Tailscale connection is offered these and no SSH alias.
- Both are read on this Mac, on the background executor when the sheet
  opens, and are sent nowhere.

A saved machine other than this Mac has `Rename…` and `Edit connection…`
in its row's `⋯` menu in Settings → Machines. Both keep the entry, so its
drafts and tabs stay with it.

- `Rename…` puts a field in the row in place of the name, with `Save` and
  `Cancel`. Return saves and Escape cancels. A name that is empty or
  another machine's is refused under the row.
- `Edit connection…` opens the sheet, titled `Edit the connection to
  <machine>`, with the saved connection filled in and its options open when
  it uses any. The same checks run, and `Save` appears only when they pass,
  so a connection that does not work is never saved. A machine in use moves
  to the link the checks opened. The sheet asks for no name.

### Machine menu — Built (step 35)

The menu shows what is happening on every saved machine, not only the one
in the window.

- A search field, focused when the menu opens. Typing filters; arrows move;
  Return chooses; Escape closes. Each row shows its Ctrl-number. Built.
  Every word typed must be in a machine's name or its address, in any
  case. The highlight moves to the first machine kept, and a filter that
  keeps none says `No machine matches “…”` above `Add machine…`. A row's
  Ctrl-number is its place in the saved list, filtered or not. Closing the
  menu from the keyboard returns focus to the control; the field is empty
  the next time the menu opens. Tab moves from the field through the rows.
- A row: the state mark (mint when reachable, hollow when not, the running
  mark while connecting), the name, and under it what the machine's host
  reports: `N working`, `N need you` in sand, `N automations`. A machine
  that cannot be reached says `Not reachable`. The current machine carries
  `This window`. Built. A count of zero is left out, a host doing nothing
  says `Idle`, and a machine not yet answered says `Checking…` beside the
  running mark. The window's own machine says `Offline` when its host is
  gone, as the control at the top of the sidebar does. Hovering a row says
  how the machine is reached.
- A failed switch stays in the menu, on its row, with the reason and
  `Retry` and `Edit connection…`. The window stays where it was, as built.
  Built: `Could not switch.` and the reason the connection gave, under the
  machine's row, then the two buttons. The arrows pass through them in
  place. `Edit connection…` opens the sheet of step 34 for that machine,
  which runs its checks again and offers to install Plait where it is
  missing. This Mac has no connection to edit, so it offers only `Retry`.
- A row opens to its details: how it is reached, its host's version, and
  `Rename…`, `Edit connection…`, `Check for host update`, `Remove…`.
  Built, with a chevron at the row's right end; one row is open at a time
  and all are closed when the menu opens.
  - `Rename…` and `Remove…` close the menu and continue in Settings →
    Machines, where a removal is still confirmed.
  - `Check for host update` is offered only on the window's own machine,
    when it is reached over SSH: the check asks the window's connection.
  - The host's version is what the machine's link last read, so the
    window's own machine, which has no link, shows none. A machine that
    cannot be reached shows the reason in its place.
  - This Mac's details say `The host on this Mac` and offer nothing to
    rename, edit or remove.
- For the counts, Plait keeps a link to each saved machine and reads the
  workspace snapshot it already reads for the current one. Links start
  after launch, never delay it, and back off while a machine is off. Built:
  - **What a link is.** A background loop per saved machine the window is
    not on. It connects as a switch would, asks the host for its newest 200
    threads, what is unread, its automations and its version, keeps the
    connection, and asks again 20 seconds later. The window's own machine
    has no link; its row is read from the window's connection.
  - **Counting.** As the sidebar counts its own machine: a thread needs you
    when it waits on you, failed, was interrupted, or finished unread.
  - **Start.** Three seconds after the window opens. Nothing at launch
    waits on a link, and a link's answer redraws only the open menu.
  - **Backing off.** A machine that does not answer is tried again after 5
    seconds, then 10, doubling to 5 minutes. One answer returns it to 20
    seconds.
  - **Ending.** A link ends when its machine is removed, when the window
    moves to that machine, or when the machine's connection is edited,
    which starts a new one. A reply from a link that has ended is dropped.
  - **Older hosts.** A host with no workspace counts nothing unread, and
    one with no automations shows no automation count.

### Every machine in one sidebar — Built (step 36)

The roadmap's [several machines in one sidebar](docs/ROADMAP.md#next). A
window still works on one machine at a time: its conversation, its tabs,
Changes, History, Files and the message box belong to that machine. What
changes is the sidebar, which can list the projects and threads of every saved
machine, so a person sees all their work without switching to find it.
With one saved machine nothing here changes what is drawn.

All of it is built; [step 36](#36-every-machine-in-one-sidebar) lists the
parts and what each left unmeasured.

**Where it comes from.** The links of step 35. Each link keeps what it
last read from its machine's host: the host's own identity and name, its
projects with their fingerprints and branches, its newest 200 threads, and
what is unread. The window's machine is live, as today; another machine's
rows follow its link, so they may be 20 seconds behind. Nothing of another
machine is kept across launches: its rows appear when its link first
answers. A machine that stops answering keeps its last rows, marked as
below, until Plait quits.

**One machine, one entry.** Two saved entries that reach the same host
(one over SSH, one over Tailscale) report the same host identity and count
as one machine: the window's own when it is one of them, and otherwise the
first in the saved list. A host too old to report an identity counts as
its own machine and lists its threads under the folders they ran in.

**Projects.** Copies of a project on several machines are one project in
the sidebar. They are matched as the client already matches them: a shared
root commit; for plain folders and repositories with no commit, the same
name; linked worktrees under their main checkout. A remote that differs
does not split a project. The window's machine's projects keep their
order; a project that exists only elsewhere follows them, in the order of
the saved machines.

- A project on one machine only, the window's, is drawn as today.
- A project with a copy elsewhere says so after its name, in hint text:
  the machine glyph and the other machines' names. The window's machine is
  not named there; the control at the top of the sidebar names it.
- A project that exists only on another machine is named the same way. Its
  `New thread here` control reads `New thread on <machine>`, and drafts on
  the first machine, in saved order, that has the project.

**Threads.** Every machine's threads are listed under their project, in
the order threads take today. With several machines listed, every thread
starts with its machine glyph in the saved tint or the hint colour. Hover
text and the accessible description name the machine for a thread elsewhere.
With only this window's machine listed, rows omit the glyph.

- Activating a thread on another machine moves the window to that machine
  and opens the thread there. It is the switch of the machine menu: the
  window stays where it is until the machine answers, and a failure stays
  on that machine's row in the menu. While it connects, the card shows the
  running mark in place of its state mark.
- A card's menu acts only on the window's machine. Another machine's card
  offers `Open on <machine>` and nothing else.
- A machine that has stopped answering draws its cards in hint text with
  `Not reachable` in place of the state word. Activating one tries the
  switch.

**Filter.** The machine menu offers `Sidebar shows` below the machines
when more than one is saved. `Only this window's machine` follows the
active machine and is the default on a new device. `All machines` lists
every saved machine. The device remembers the choice across launches.
See [step 56](#56-one-machine-control).

**Needs you.** The count is every listed machine's threads that need the
person, counted as the machine menu counts them; a machine that is not
answering counts for nothing. The overview lists what waits on other
machines in a part of its own above the window's cards, with machine
badges, and opening one moves the window as above.

**New thread.** `New thread` and a project's own control draft on the
window's machine. In a draft with more than one saved machine, the machine
chip at the start of the message box's settings row is a control that lists
the saved machines, each with the folder the draft's project has there, or
`This project is not known there.` Choosing another moves the window to it,
opens the same project there when that machine has a copy and a draft with
no project when it has none, and keeps the words already typed. It connects
first and never falls back to another machine by itself: until the machine
answers the window and the draft stay
where they are, and a failed or cancelled switch moves nothing. The words
are copied, not moved, so the draft left behind still holds them. With one
saved machine the chip stays a label.

**Automations** stay the window's machine's own section.

**Not in this step.** Each copy's branch beside its machine and how far it
is ahead or behind; linking and unlinking copies by hand; adding a project
to another machine from here; another machine's rows kept across launches;
another machine's rows updating as fast as the window's own.

## Automations — Planned (steps 31 to 33)

Agreed on 2026-12-01 after a review of creating an automation and reading
its runs. The Guide's [Automations](docs/guide/automations.md) holds the behaviour and
[Automations](docs/AUTOMATIONS.md) the host contract; these steps change presentation only.

### Card — Built (step 31)

An automation's card uses the thread's marks, because its runs are turns of
one thread.

| Line | Left | Right |
| --- | --- | --- |
| 1 | The state mark of the automation's thread, by the table in [Thread cards](#thread-cards), then the name | The state word when the thread needs the person; the card menu on hover or focus |
| 2 | A clock glyph and the schedule in words. `Paused` in sand comes first when it is paused, and its reason follows | The next run, as built |
| 3 | The latest run: `Started 6m ago`, `Skipped: <reason>`, `Missed`, as the host recorded it | — |

- While the host prepares an automation the mark is the running mark and
  the word is `Preparing`. When set-up failed the mark is coral, the word is
  `Failed`, and the reason is on line 2.
- The receipt the host calls `queued` is shown as `Started`: it means the
  host accepted the run.
- The folder moves to hover text, which keeps everything it holds today.
- A paused automation's reason, when the host gave one, is the line under
  line 2, in sand. A thread the thread list has not read yet is drawn as
  one with nothing new.
- The card menu, and right-click: `Run now`, `Pause` or `Resume`, `Edit…`,
  `Delete…`, with the checks and words the thread's strip uses. A card whose
  set-up failed offers `Delete…` and `Edit and try again…`, and opens that
  menu when chosen, having no thread to open. `Edit and try again…` opens a
  new form with the failed set-up's settings, nothing fixed; creating it
  deletes the failed one. `Delete…` asks under the card unless the
  automation's thread is open, where the strip asks.

### Runs — Built (step 32)

The strip at the top of an automation's thread has `Runs`: the receipts
the host returns, newest first. It is closed at first, drawn as a
disclosure with the count and, in sand, how many were skipped or missed. A
strip with no receipts draws no `Runs`.

Open, it is a list up to 172 high that scrolls, one row 22 high per
receipt:

| Column | Content |
| --- | --- |
| When | When it was due, on the wall clock of the automation's time zone, in the code font and hint text: `Tue, Dec 1 at 09:00`. If this machine cannot read that zone's rules, the age: `3h ago` |
| What | `Started`, `Skipped`, `Missed`, `Paused` or `Failed`, with the host's reason after a colon. `Started` in main text, the rest in their state colour |
| Ending | For a run that started: `Finished`, `Failed`, `Stopped` or `Interrupted`, when the host recorded it |

- A receipt's request ID is its turn's, so the ending is read from the
  thread's turn records with no change to the host contract
  ([Automations](docs/AUTOMATIONS.md#a-receipt-and-its-turn)). The host
  records endings for Git projects only, and the client holds the newest
  records, so a run in a plain folder or an old run says only `Started`.
- A row whose message is loaded in the conversation is a control: it
  scrolls to that run's message, opening its turn first if it is folded.
  Other rows are text.
- The newest 50 receipts are drawn; `and N earlier` counts the rest.

### New automation — Partly built (step 33)

The form keeps its fields and what it sends. It changes how they are
asked. The order, the read-back, the suggested name, the machine in the
header, the next runs, the lists for when, the two places, the options
and creating with a first run are built; `starting from` is planned.

- **Order — built.** Instructions, When, Where, Agent, then a box that
  reads the automation back: `Every weekday at 09:00, Pi will work in
  forecast on studio, in its own worktree.` A plain folder ends `in place`.
  The time zone follows the time in brackets when it is not the device's.
  The time is in 24-hour form until the pickers below are built. The
  sentence is left out until the schedule reads and a place is chosen.
- **Name — built.** Under the sentence, `Each run is a new turn in one
  thread, named:` and the name. Until the person types one, the name
  follows the instructions: their first sentence, cut at a word to 48
  characters and never ending on a word such as `the`. A form made from a
  titled thread or a draft keeps that name. The form opens in Instructions.
- **Machine — built.** The form's header names the machine the automation
  will live on, as `On studio`.
- **When — built.** The kind as today, and weekdays from chips. The time,
  the minute of an hourly schedule, the date of a one-time schedule and the
  time zone are chips: `At 09:00`, `At minute :15`, `On Fri, Dec 4`,
  `America/Chicago`. Each opens the searchable list the other pickers use:
  every half hour, every five minutes, the next 90 days, and the device's
  time zones. The list also takes a typed value, so a time such as `07:45`,
  a later date such as `2027-03-01` or a zone by its full name can still be
  given, and nothing asks for a format. The time zone starts as the
  device's. Times stay on a 24-hour clock: the device's time format is not
  read.
- **Next runs — built.** Under When, the next three run times, computed
  by the rules the host uses, time zone and daylight saving included:
  `Next: Tue, Dec 1 at 09:00 · Wed, Dec 2 at 09:00 · Thu, Dec 3 at 09:00`,
  in the schedule's own zone. A `Once` time in the past says `That time has
  passed, so this would not run.` The line is left out until the schedule
  reads and the zone's rules are found; the rules are read off the render
  thread. The host still decides when a run starts.
- **Where — built, but for `starting from`.** Two choices: `Its own
  worktree`, with the project, and `In place`, for a plain folder. The old
  third choice, `An existing worktree`, is gone: it offered the same
  projects and was placed the same way. A saved automation whose target is
  a worktree still opens and saves as it was. Planned: `starting from` a
  branch or worktree of the project. The host starts from the current
  commit of the checkout it is given, so this needs a check of what it does
  with a worktree's checkout, and a branch needs a host change to agree.
- **Options — built**, closed at first: `If a run is missed`, as `Start if
  under 12 hours late` (30 minutes for hourly), `Skip it`, or `Custom…`
  with a window to type. Each is one catch-up window, which is what the
  host takes. `Skip it` sends one minute, not zero: the host starts a run
  only when it is no later than its window, so a window of zero misses
  every run, on time or not (issue #360). A typed `0` is saved as asked
  with a warning that says so. Options open by themselves on a saved choice that is not
  the default, and on an error inside.
- **Create and run once now — built**, beside `Create`: it creates the
  automation, asks for a run with the built Run now once the automation is
  set up, and opens the thread. The wish is held by the window, not saved:
  it waits up to two minutes for set-up, and ends without a run if set-up
  fails, the connection drops, or the app quits first. A set-up that is
  still going after two minutes says so on the card. Retrying an attempt
  the host did not confirm keeps the wish; an edit is never offered it.

## Agents — Built (steps 59 and 60)

A harness can start agents of its own, and commands that keep running in
the background. Today the adapters drop them: the parent's call sits with a
running mark until it returns. Plait shows each one as it starts: what it
is, whether it is still running, and what it is doing. Each is called an
agent and the list is `Agents`, as
[Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md#words)
has it.

Unlike the other planned parts, this one changes the host contract. The
[roadmap](docs/ROADMAP.md#harnesses-and-tools) agrees it and
[Host](docs/HOST.md#agents-a-thread-starts) specifies it. Three rules hold
everywhere below:

- **Read-only.** Plait starts, steers, and stops none of them and adds no
  orchestration. Nothing here has a control that acts on an agent.
- **Only what was reported.** The desktop draws a field only when the host
  sent it. It never infers a state, a model, or progress, and it does not
  call an agent finished because its parent's call returned.
- **Nothing without a report.** A thread on a host that does not send the
  report, or under a harness that reports none, looks as it does today.

### What an agent is drawn with

| Part | Drawn |
| --- | --- |
| Mark | A 7-point dot: blue and still while the agent is starting or running; hollow, in the hint tone, once it ended or while it is paused; coral when it failed. Never the running mark |
| Harness mark | Only when the host names a harness for the agent and it is not the thread's own: that harness's mark at 13 (11 on a sidebar card) in the hint tone, and the harness's name where the agent's name would be |
| Name | What the harness calls this kind of agent (`Explore`), in main text at medium weight. Left out when not reported |
| Task | One line in secondary text, truncated. For a command, the command in the code font |
| State word | `Failed` in coral; `Stopped` and `Paused` in hint text. Running, finished, and an end that was never reported have no word |
| Doing | While it runs: its latest step, a verb and a target in the code font, in hint text, as a work row reads. Only when reported |
| Time | Once it ended: how long it ran, in the code font and the hint tone, when reported. Its step and token counts are drawn under Counts and Hints and are always in its hover text and accessible name |

- **One running mark per region.** A running agent is a still dot, the
  [mark for one part of a task](https://github.com/mostlyheath/stillwater/blob/main/APPS.md#marks).
  The running mark stays on the line that sums them: the turn's state line
  and the thread's card. In the panel it is on a step of the open agent
  that is itself running, or on that agent's heading when the agent runs
  and no step is known to. Several agents at once never make a row of
  running marks. Tool calls keep the running mark they have today
  ([step 46](#46-conversation)), so a region can show theirs as well.
- **No end reported.** When the harness's process ended before saying how
  an agent ended (the run was stopped, or the host restarted), the agent
  has a hollow dot and no word. Its hover text and accessible name say `No
  end was reported`. Plait does not guess one.
- **Another harness as an agent.** When Claude Code starts Codex or Pi from
  a shell, Plait is told only that a command is running. The host names a
  harness for it when the command's program is that harness's own, and the
  row then shows that harness's mark and name. Nothing inside that agent
  is visible: it has no steps, no tokens, and no model. A command wrapped
  in a script is not recognised and stays a command.
- **Accessible name.** The agent's name, task, and state in words, then
  what it is doing or how long it ran.

### At the call — Built (step 59)

An agent's row takes the place of the work row of the call that started it.
It is a [work row](#work--built): 26 high, 12-point, one line, and its
height never changes.

```
● Explore   Find where frames are dropped      Read transcript.ts
○ Explore   Read the SDK's task events                       28s
● Codex     Review the contract draft
```

- The mark, the harness mark if any, the name, and the task are at the
  left; at the right, what it is doing while it runs, then its state word
  and its time once it ended.
- Until the host reports an agent for a call, the call is the tool row it
  is today. When the report arrives the row changes in place.
- An agent started by another agent is a row under the one that started it,
  indented 16. It is added below its parent's other rows, at the live end
  of a running turn, where rows are arriving anyway.
- A call that started several agents has one row for each, in the order
  they started.
- An agent the host ties to no call has a row at the end of its turn's
  work. An agent whose parent the desktop does not have yet is drawn
  without the indent and moves under its parent when that arrives. No row
  is made for a call the conversation does not have.
- A row that is added, moved, or removed above what the person is reading
  keeps what they are reading where it is.
- A running agent's row stays out of the `N earlier steps` fold, which
  otherwise hides all but the latest five calls. An ended agent's row folds
  like any other.
- The row opens in place, as a work row does, to what the agent was asked,
  its latest steps as work rows (five, then `N earlier steps`), and its
  result or the harness's own words about how it ended. It shows no
  transcript.
- A finished turn folds its agents' rows with the rest of its
  [work](#folded-work--planned-step-20).

### The state line's list — Built (step 59)

The conversation rows scroll away and the panel is closed by default, so
the count and the list are also one step from where the eye already is.

- While any agent is running, the turn's state line reads `3 agents
  working` (`1 agent working`) beside the running mark, in place of the
  host's `Running tools…`. With no agent running and a background command
  running, it reads `1 command running`.
- While the thread has agents in its current turn, the state line is a
  quiet control. It opens a floating list on the menu surface, with the
  floating shadow: one row per agent of the turn, in the order they
  started, drawn as above, nested ones indented. The list goes away again
  and moves nothing.
- Activating a row opens the panel's
  [Agents tab](#the-agents-tab--built-step-60) on that agent.
- When the end of the conversation is out of view, the header's `Working`
  pill carries the same words and opens the same list.
- When something is still running after its turn ended, the state line
  stays under the turn's closing line with the same words and the same
  list, until nothing is running.
- Keyboard: the state line is in the Tab order while it is a control;
  Return or Space opens the list, the arrows move in it, Escape closes it.

### On the thread's card — Built (step 59)

- **The count.** While a thread has running agents, its
  [card](#thread-cards) says how many at the end of its first line: `3
  agents` (`1 agent`), 11-point, hint tone. A background command is counted
  only when no agent is running: `1 command`. A state word (`Approve`,
  `Failed`, the queue's label) takes that place when the card has one. A
  count of zero is not drawn. The card's own mark is unchanged.
- **Opening it.** The count is a quiet control. Activating it, or pressing
  Right Arrow on the focused card, lists the agents under the card's lines;
  Left Arrow closes the list. It is closed by default, and whether it is
  open is remembered per thread on the device.
- **The lines.** One line per agent of the thread's latest turn, and per
  agent still running from an earlier one, 11-point hint text, indented 15
  under the title: the mark, the harness mark if
  any, the name, and the task, truncated. The row’s state word, when present,
  appears at the right. Activating a line opens the
  thread and shows that agent.
- **Calm.** Opening the list is the person's action, so the card may grow
  then. While it is open:
  - Lines are only added. An agent that ends keeps its line, with its ended
    mark. The list is cleared when the thread's next turn starts or when
    the person closes it.
  - It is bounded: six lines, then `N more` in hint text. `N` includes
    agents the host counted and could not record.
  - A card that grows or clears above what the person is reading in the
    sidebar keeps what they are reading where it is.
  - It never opens or closes by itself. A thread that starts ten agents
    while its card is closed shows only the count.
- **Cost.** The thread list carries a count per thread and nothing else
  about its agents. The desktop asks the host for a thread's agents only
  while that thread's card is open.

### The Agents tab — Built (step 60)

The [panel](#panel--planned-step-15) gains an `Agents` tab after History,
listed only while the thread has an agent. The tab is a name with no count:
the state line counts.

- **The list** is at the top: every agent of the thread, newest turn first,
  drawn as above, nested ones indented. The selected row has the selection
  fill and is the heading of what is under it. When the host counted agents it
  could not record, the list ends with `N more` in hint text.
- **Under it**, the selected agent: what it was asked, its latest steps as
  work rows, and its result or the harness's words about how it ended. For
  a command, only the command. While the selected agent runs, the one
  running mark for agents is on a step that is itself running, or on the
  agent's heading when none is known to be.
- **Opening it.** Show Agents in the View menu and the palette opens the
  panel on this tab; it is listed only while the open thread has an agent.
  So does a row of the state line's list. A row in the
  conversation still opens in place.
- It holds no transcript and no output of a command; both are separate
  questions ([More in the panel](#more-in-the-panel)).

### Not covered

- Plait starting, steering, or stopping an agent.
- An agent's whole transcript.
- The output of a background command. It must not become a terminal.
- A harness's own CLI run as an ordinary command that the turn waits for:
  the harness reports no task for it, so it stays a command row.
- Codex, Pi, and ACP threads. The host's shape names no harness, so their
  adapters can fill it later; only Claude Code threads report agents in
  the first build.

## Other views — Built

- Worktrees uses a branch graph with neutral lanes and nodes, state colours,
  readable branch and thread labels, and a detail pane (no heading of its own;
  the tab says Worktrees). Place detail beside
  the graph when wide and below it when narrow. Name unknown or bounded
  measurements rather than displaying a false zero.
- Linear issues, as built.
- Settings and Project settings are centred window modals over the sheet.
  Preserve the underlying selection and draft, keep focus in the modal, and
  return focus on dismissal. Opening another project's settings does not
  select that checkout.
- The palette, pickers, menus, and toasts keep their content and behaviour.
  Step 11 gives them the raised fill, a 1-point outline, 12 corners (14 for
  the palette), and the floating shadow; the palette keeps its scrim.

## Interaction — Built

These rules hold for built and planned parts alike.

- Use native menus, traffic lights, and folder picker. Show keyboard focus and
  accessible names, including full paths and state where visible text truncates.
  Do not rely on colour alone. Keep long lists virtualized.
- Use neutral selection and hover fills. Reserve pills for meaningful metadata.
  Name loading, offline, failure, and refusal states and give a useful recovery
  action where one exists. Explain disabled controls in hover text.
- Image attachments show thumbnails and removal before sending. Show upload,
  failure, and refusal states without silently losing a draft. Follow the
  [host contract](docs/HOST.md#protocol-version-6) for limits.
- Approvals show the exact effect, risk, protected paths, and explicit choices.
  Keyboard shortcuts use the same availability checks as the buttons.
- Changes separates staged and unstaged diffs. File rows name status and path;
  diff actions appear where applicable. Keep commit results and unavailable
  branch actions legible. History shows commit identity, message, and patch.
- Files is read-only. Editor and terminal handoffs use the configured choice or
  a custom command with placeholders; report failures in plain language. Remote
  file handoffs are unavailable as described in the [remote guide](docs/REMOTE.md).
- Settings place controls at their scope: thread choices in the message box,
  project choices in Project settings, and app or host choices in Settings.
  Mask credentials and make reveal explicit. Confirm trusted command access
  with its consequences.
- Find shows match count, navigation, and current match without relying on colour.
  State when conversation results cover only loaded messages. The palette and
  pickers use a centred search field, compact rows, and keyboard hints.
- Toasts and system notifications fire as built: when a thread that is not in
  view changes to waiting for approval, failed, interrupted, stopped, or
  finished, unless notifications are muted.

## Keys

Action IDs do not change, so saved keys keep working. The build order gives
some actions a new title and target, adds one, and retires three. Change
`ACTIONS` and the [shortcut list](docs/SHORTCUTS.md) in the step named.

| Default | Action | ID | Step |
| --- | --- | --- | --- |
| Cmd-L | Toggle Panel (was Toggle This Turn) | `view.toggle_inspector` | 15 |
| Cmd-Backslash | Fill Panel (was Toggle Work View) | `view.toggle_work` | 15 |
| Cmd-Shift-1 | Conversation: closes the panel and focuses the conversation | `view.conversation` | 15 |
| Cmd-Shift-2 | Changes: opens the panel on Changes | `view.changes` | 15 |
| Cmd-Y | History: opens the panel on History | `view.history` | 15 |
| — | Files: opens the panel on Files | `view.files` | 15 |
| Cmd-Option-Right | Focus Next Pane: conversation, then panel | `pane.next` | 15 |
| Cmd-Option-Left | Focus Previous Pane | `pane.previous` | 15 |
| Cmd-Shift-E | Every Thread | `view.overview` | 18 |
| Cmd-Option-J | Next Thread Needing Me, unchanged | `thread.next_needing_me` | — |
| — | Quote Selection | `conversation.quote_selection` | 23 |
| — | Split Pane Right, Split Pane Down, Close Pane: removed from menus and the palette; a saved key for one does nothing | `pane.split_right`, `pane.split_down`, `pane.close` | 24 |

Every other shortcut is unchanged, including the tab keys while tabs are
hidden.

## Tokens

Colours are semantic roles in `plait_client::theme::Palette`. Step 11 adds
three roles and changes the default values. The names in code are in
parentheses.

### Text and surfaces

| Role | Used for | Dark default | Light default |
| --- | --- | --- | --- |
| Navigation (`rail`) | The window and sidebar; the panel; wells inside a raised surface | `#11131b` | `#efefec` |
| Background (`bg`) | The sheet; diffs and code | `#171a24` | `#f7f7f5` |
| Panel (`panel`) | The message box, cards, the header of a list | `#1f2330` | `#ffffff` |
| Raised (`raised`, new) | Menus, pickers, the palette, toasts, bubbles, standard buttons | `#272c3b` | `#ffffff` |
| Border (`border`) | Hairlines | `#252a38` | `#e3e3df` |
| Control outline (`edge`) | Outlines of controls, boxes, and floating surfaces; the line | `#363d52` | `#d3d4cf` |
| Selection (`selected`) | The selected row, tab, chip, or segment; a clear step from every surface, raised ones included, and past hover | `#3a3e4d` | `#dadad6` |
| Hover (`hover`) | A hovered control or row | white at 4% | black at 4% |
| Emphasis (`strong`, new) | Titles, the selected item, bubbles, the primary button's fill | `#e9ecf4` | `#16181c` |
| Text (`text`) | Reading text and values | `#cdd2df` | `#2b2e33` |
| Secondary (`muted`) | Labels, controls at rest, metadata that matters | `#9aa2b8` | `#5d636e` |
| Hint (`subtle`) | Ages, counts, paths, placeholders, key hints | `#767f97` | `#737985` |
| Faint (`faint`, new) | Chevrons and other decoration, disabled controls | `#545c73` | `#a4a8b0` |

The dark default is a new built-in palette, Stillwater Deep. The light
default is the built-in light palette as it is, with the three new roles.

Contrast, measured against the background, as bands every shipped theme
keeps:

| Tone | Band | Dark default | Light default |
| --- | --- | --- | --- |
| Emphasis | above Text | 14.7 | 16.6 |
| Text | 9.5 or more, and in a dark theme no more than 13.5 | 11.5 | 12.7 |
| Secondary | 5 to 7.5 | 6.8 | 5.6 |
| Hint | 3.5 to 4.7 on the background, and 3 or more on Panel, Raised, and Navigation | 4.3 | 4.1 |
| Faint | under Hint; no floor, because it never carries information alone | 2.6 | 2.2 |

- Text is at least 1.35 times Secondary in contrast ratio, and Secondary at
  least 1.35 times Hint. That step is what Stillwater's earlier mapping
  lacked (12.3, 7.9, 6.5).
- Navigation is always the darker of the two grounds, in dark and light
  themes alike, so the sheet reads as lying on it.
- Text that carries information is never Faint: an age, a count, a path, or
  a placeholder is Hint.

State colours keep their values in every theme:

| Role | Dark default | Light default |
| --- | --- | --- |
| Addition / selected option / passed / finished and unread (`mint`) | `#70d689` | `#1d7a5a` |
| Running / modification / link / focus (`blue`) | `#74cde2` | `#2f62b8` |
| Thread identity / keyword (`violet`) | `#ec8ac7` | `#6f4fc2` |
| Attention (`amber`), called sand on this page | `#eec96e` | `#8a5f0a` |
| Error, failed, deletion (`red`), called coral | `#ec7368` | `#b53a4c` |

Accents keep 3:1 or more on Background, Panel, and Raised. Diff lines use a
gutter mark and a tint of mint or coral at 11%. Code uses semantic syntax
colours; plain identifiers remain main text. A state always has a word or a
mark beside its colour.

**Themes.** Every shipped theme is held to the bands, so hierarchy does not
depend on the theme a person picks.

| Built-in | What changes |
| --- | --- |
| Stillwater Deep (new, the dark default) | The values above, with Stillwater's accents |
| Stillwater | Keeps its ground `#1f222e`, panel, and text. Navigation becomes `#191c26`; Secondary becomes its comment gray `#9da5bf` (6.5); Hint becomes `#7f879f` (4.4); it gains Emphasis `#eef0f6`, Raised `#313647`, and Faint `#5f667a` |
| The built-in dark | Already in the bands (12.3, 6.6, 4.5). Navigation becomes `#151618`; it gains Emphasis `#eceef2`, Raised `#323439`, and Faint `#595e69` |
| The built-in light (the light default) | Already in the bands. It gains the three roles in the table above |

A person's saved choice of theme is kept. Bundled and imported Base16
themes derive the roles: Navigation is the background mixed toward black
(in a dark theme) or toward the text (in a light one) until it is the darker
ground; Panel and Raised are the background mixed toward the text; Emphasis
is the text mixed toward the scheme's brightest foreground; Secondary, Hint,
and Faint are the background mixed toward the text until each sits in its
band. A theme that cannot meet a band keeps the nearest readable value, as
the floors do today.

### Shape, elevation, and size

| Token | Value |
| --- | --- |
| Corners: controls, rows, cards in the sidebar | 7 |
| Corners: chips, panel tabs, menu items | 6 |
| Corners: the sheet, the message box, cards, menus, bubbles | 12 |
| Corners: the palette | 14 |
| Corners: pills and dots | full |
| Floating shadow, dark | `0 18 44 −12` black at 70%, and `0 2 8` black at 40% |
| Floating shadow, light | `0 14 36 −12` `#242a3e` at 22%, and `0 2 6` at 8% |
| Box shadow (the message box) | `0 8 24 −10` black at 45% (dark), `#242a3e` at 14% (light) |
| Focus | a 1.5-point outline in blue, 1 outside the control |
| Buttons | 28 high, or 24 where a row is 28 to 30 high; 11 of padding at the sides; 12-point medium |
| Icon buttons | 28 square, or 22 inside a row; glyphs 16, or 13 to 14 in small controls |
| Segmented control | a track in the navigation fill with a border; segments 22 high |
| Key hints | 17 high, 4 corners, 10.5-point code font, on the hover fill |
| Dots | 7; 9 where a card or bar names the state |
| Spacing | Gaps, padding, and margins are 4, 8, 12, 16, 24, or 32; inside a control 2 and 6 are also allowed; space inside a group is at least one step smaller than the space around it |

The shared control currently draws a hollow 1.5-point blue inset outline on
keyboard focus. The specified 1-point exterior gap awaits native review
and support for drawing the outline outside the control.

Shadows are written as x, y, blur, spread, as GPUI's box shadow takes them.

**Buttons.** Three kinds, all from `theme::control`:

| Kind | At rest | Hover | Pressed |
| --- | --- | --- | --- |
| Primary (`Tone::Primary`) | Emphasis fill, background-coloured text | 88% opacity | 70% opacity |
| Standard (`Tone::Filled`) | Raised fill, control outline, main text | Selection fill, outline in the faint tone | 70% opacity |
| Quiet (`Tone::Ghost`) | No fill, secondary text | Hover fill, main text | 60% opacity |

### Type

The interface font is IBM Plex Sans, bundled in Regular (400), Medium (500),
and SemiBold (600) under the SIL Open Font License; Settings → Appearance →
`Interface font` offers `Plex Sans` (the default) and `System`. Code, paths,
commands, branches, and ticking numbers use the device's code font, the
system monospaced font unless the person names one, at the code size (12 to
14). Numbers that change in place use tabular figures.

| Size | On a line of | Used for |
| --- | --- | --- |
| 20 semibold | 26 | Not used yet; reserved for a page title |
| 14.5 | 23 | Reading text: requests, replies, the draft (21) |
| 14 semibold | 20 | The header's title; the bar of Every thread |
| 13.5 | 19 | Rows, menus at rest, card titles in Every thread (semibold) |
| 12 | 17 | Buttons, tabs, sidebar card titles (medium), work rows, the closing line, menu items |
| 11 | 15 | Metadata: ages, counts, chips, state words, group labels |

Except for the 10.5-point key hints, the minimum is 11 points. No
letter-spacing: the pinned GPUI has none. Conversation,
message box, and settings content are capped at 760. Render timings are an
optional diagnostic, not permanent chrome.

### The running mark

A thread, tab, tool call, or card that is working shows a ring three
quarters closed, in blue, turning once in 0.9 seconds. It is one SVG drawn
once and turned by the renderer, so it re-renders no view. Under Reduce
Motion it is the same ring, still. It is 13 across, or 11 on a sidebar
card's second and third lines. It is the only thing in the app that moves
on its own.

## How much to show — Planned (steps 39 to 54)

Plait is already calm in the transcript. What is left is one fact said in
several places, controls that are rare but drawn at full weight, and a
Settings window that explains more than it asks. Nothing is removed from the
app unless a line says Cut; everything hidden stays one key or one click
away. The default is for a person in their first minute.

The eight rules are shared with Sidelit and are written in
[Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md#how-much-to-show).
Change one there first. They are listed here only so the steps can be judged
against them.

1. One main action per view; it is the only control at full weight.
2. Say each fact once, where the eye already goes for it.
3. Diagnostics appear when something is wrong or uncertain.
4. A control appears when its state exists.
5. Decide by default; show a picker only when there is a real choice.
6. Weight follows importance: fill, color, and red are for the main action
   and for danger about to happen.
7. One name per thing, on its button, in its menu, in Settings, and in the
   guide.
8. A new feature gets no new permanent control.

### How hidden things are reached

| Way | Today | To build |
| --- | --- | --- |
| The command palette, `Cmd-K` | Built. It lists the menu items and palette entries of the table in `ui/actions.rs`, with their keys | Entries for the switches below |
| The native menus | Built, from the same table. The View menu includes Toggle Sidebar, Every Thread, Toggle Panel, Toggle Changed Files, and Toggle Diagnostics. Every item is built unchecked, so none shows a check mark | A check mark on an item, and a `Show` group in View (step 39) |
| A row's `⋯` button on hover | Built on a sidebar project row, a thread card (this machine's and another's), and an automation card. It shows on hover and on keyboard focus; a thread card shows it when the button has focus | Check every other control that shows on hover, and make it show on focus too (each step below, and step 54) |
| Right-click | Built on sidebar project rows, thread cards (this machine's and another's), and automation cards; it opens the same menu as `⋯`. Nowhere else | Nothing. Right-click is a second way into a menu that exists; no menu opens only by right-click |
| Show switches | None. `Toggle Diagnostics` (`Cmd-Shift-D`) is a session-only switch that is off at launch | Four, below |

A control that shows on hover also shows when the row or the control has
keyboard focus. That is a rule for every step here, not a feature of one.

### The Show switches

Four named switches, each off by default and remembered per device. They are
in View → Show and in the palette. There is no switch for everything.

| Switch | Brings back | Why it is a switch |
| --- | --- | --- |
| Thread Models | The model line under each thread in the sidebar | A model under every thread doubles the height of the list; it is also on hover |
| Header Chips | The project chip in the header while the sidebar is visible | The sidebar's selected row already names the project; the machine chip is always shown |
| Diagnostics | A patch's timing and the diagnostics line at the foot of the sheet | It is today's `Toggle Diagnostics`, now remembered |
| Counts and Hints | Step counts on a turn record, `no files changed`, the graph's node count, and the line-number hint in the Changes panel | Each is true but needed once, if at all |

The changed-files strip above the message box is not a fifth switch,
because it stays on by default. It had a toggle in two places: View →
Toggle Changed Files, and a Show or Hide row in Settings → Appearance. Both
wrote the same preference. The View item and its palette entry stay; the
Settings row went (step 49), so the toggle is named in one place that
Settings does not repeat.

### Calm

Nothing moves, flashes, or asks for attention unless the person has to act.
This is the rule of [Motion is feedback](#rules-for-drawing) written for
layout, and it does not change it: the only motion that repeats is the
running mark, and layout does not animate before
[step 26](#26-motion-measured) has measured its cost.

- A control that appears with its state takes a place reserved for it, or
  the end of its row. It must not move anything beside it.
- The top of what a person is reading never moves. Things that come and go
  (the changed-files strip, a banner, an update, the header's `Working`
  pill) take space at an edge that does not push the text: the end of a row,
  or the bottom, where the conversation already scrolls under the message box.
- A note that goes away after a moment does so without animation.

### Where a new feature goes

In the palette and the menus first. It earns a visible control by being used
in every session, and the pull request says how that was seen.

## Needs agreement

Each of these changes the protocol, stored state, permissions, or scope the
[roadmap](docs/ROADMAP.md) has not agreed. None is built by the steps below.
Agree it, then specify it here before building.

[Checks after a run](#checks-after-a-run) and [Attempts](#attempts) are the
base for Taste, guides, and Takes in
[The craft lane and the chore lane](docs/CRAFT.md), which plans their host
primitives.

### Thread summary additions

The thread list the host sends has an identity, a checkout, a model, a
status, a title, two timestamps, an archived flag, whether an approval is
pending, the harness, and the checkout queue. A card can draw nothing else
without asking the host again for each thread, which the sidebar must not
do. To agree: adding to the summary, at a new protocol version,

- the thread's branch, for every thread;
- when the current run started, so a working card can show elapsed time;
- totals of what the thread changed (files, added, removed), from its turn
  records, with no Git read;
- a short line saying what the run is doing now;
- the pending approval's summary and risk, so Every thread can answer it,
  with the same checks as the conversation.

Each costs the host work on every thread on every change; agree the cost
and the cadence with the field.

### Turn timing

Turn records carry one timestamp, taken when the record was made. The
runtime stores when each run started and finished and does not send it. To
agree: sending both on the record, so folded work can read `Worked for 2m
28s · 9 steps` and the closing line can give a duration. Until then no
duration is drawn anywhere.

### Limits

Provider limits are not parsed, and a run that ends on a usage limit shows
a generic failure. To agree: what the host may read from each harness
(limit events, reset times), where it is stored, and showing it in the
sidebar's foot as one meter per provider; and the failure text for a run
stopped by a limit. Usage totals are on the roadmap as proposed.

### Pull requests and remote checks

Nothing reads pull-request or CI state. To agree: which service, with whose
credentials, how often, and a pill beside the Git step.

### More in the panel

- **Preview.** A rendered document from the checkout, with selection quoted
  into the message box. Rendered documents are proposed on the roadmap. The
  Markdown drawing is tied to the conversation's selection and Find today
  and needs an owner of its own.
- **Checks.** A tab for [checks after a run](#checks-after-a-run).
- **Saved panel state.** Whether a tab's panel is open, and on what, stored
  per tab with the host's per-device state. Saved state and protocol.
- **Output.** The output of a command the agent ran, read-only, with no
  input. Agree that this is not an embedded terminal.
- **Several files at once.** A stack of every changed file with its diff
  costs one read per file. Agree a bound before drawing it.
- **Viewed marks** on files of a diff: stored state.

### More in Every thread and the message box

- Acting from a card: allowing or denying an approval, undoing the latest
  turn, trying a failed run again.
- A choice beyond `Allow once` and `Deny once`: permission rules.
- Commit and push as one action from the header: it stays inside the Git
  write allowlist but chains two writes with one confirmation.

### Checks after a run

Commands the person selects for a project; the host runs them after a turn and
stores the results with the turn's record.

- Closing line: `N of M checks` after the steps.
- Panel, Changes on `This turn`: one row per check — a mark, the command in
  the code font, and at the right what the host reports (exit state,
  duration).
- States, each in a word and a mark: passed (mint), failed (coral), running
  (blue), not run (hint). Never show a check as passed without a stored
  result, and do not summarize output the host did not parse.

To agree first: where checks are defined, the permissions they run under, how
results are stored and bounded, and the protocol.

### Attempts

This is the proposed answer to the roadmap's
[prompt tree](docs/HOST-FIRST.md#the-prompt-tree) exploration: a retry or an
edit of a request is another **attempt** of that request. Attempts are
siblings, not separate kinds of branch.

- The request shows `Attempt 2 of 2`, with previous and next controls.
- The other attempts hang under the request as one-line stubs: the attempt's
  number and first line, its state (`Undone`), `N steps · N files`, and
  `Compare`.
- Choosing an attempt moves the thread to it; files change only by the host's
  undo and redo rules.

To agree first: the tree's model, how it spans worktrees, and files changed
since an attempt was recorded.

### Shared with Sidelit

Stillwater for apps asks for two things this page does not do. Changing
either changes every shipped theme and its tests, so agree it first.

- **The hint floor.** That page asks for hint text at 4.5:1 or more on the
  background and navigation, with a step of 1.3 between tones. The
  [bands here](#text-and-surfaces) allow hint from 3.5:1 with a step of
  1.35. A 4.5:1 floor leaves too little room for 1.35.
- **Deep's text.** Stillwater Deep here uses `#cdd2df` for text and
  `#9aa2b8` for secondary. The Stillwater palette has `#c6ccda` and
  `#9099b1`.

## Direction

Where the design is heading. Each idea reuses the marks and the record, and
each is held back by a product rule named here. Until that rule changes by
agreement, do not build, mock in the shipped app, or hint at any of them.

- **Benches.** A named panel arrangement with its checks, kept with the
  project, so a kind of work (code, a demo, a guide) opens the way it is
  done. Waits for checks and saved panel state.
- **Kept while away.** A standing promise about a project: one sentence, the
  check that proves it, and what an agent may do alone to keep it. A
  `While you were away` view lists what was kept, with each fix's record.
  Held back by: no hidden execution; unattended automations are not agreed.
- **Why is this line here.** Files marks the lines a turn wrote. A story pane
  follows one line back: what was asked, the attempt that was dropped, the
  attempt that wrote it, the checks that passed, the commit. Held back by:
  tracing lines to turns is not agreed.
- **Several attempts at once.** More than one agent attempts a request; they
  show side by side, chosen by checks first and smallest change second. A
  time marker shows the code as it was at any turn. Held back by: no agent
  orchestration.
- **Receipts.** Each commit carries the request that led to it and the proof
  that it worked, stored in the repository, with `Run the proof again`. Held
  back by: the Git write allowlist.

## Build order

Steps 0 to 9 built the layout listed under
[Built today](#built-today-to-be-replaced) and were released in
`v0.1.0-preview.80`. They were checked by tests and by scenes rendered on
Linux; the native app was not inspected before release
([#130](https://github.com/mostlyheath/plait/issues/130)). Steps 10 to 26
replace that layout with the one on this page. Every one of them is
presentation only.

### Decisions these steps assume

Each is recorded here so a step can be built without asking again. Changing
one changes only the step named.

| # | Decision | Assumed | Changes |
| --- | --- | --- | --- |
| D1 | How turns are drawn by default | `Bubbles`; `On the line` is a setting | The default in step 19 |
| D2 | Whether thread tabs show by default | Hidden; the header shows the title. `Show` is a setting | The default in step 16 |
| D3 | The dark default | Stillwater Deep, a new built-in; Stillwater stays selectable, with its secondary and hint tones moved into the bands | A constant and one palette in step 11 |
| D4 | The interface font | IBM Plex Sans, bundled; `System` is a setting | Step 12, which can be skipped whole |
| D5 | Work view's splits and This turn | Removed; the panel replaces both | Step 24, which can be skipped whole, leaving the code unreachable but present |
| D6 | What `Needs you` does | Opens Every thread; the list is no longer filtered | Step 18 |
| D7 | The status line | Removed; its parts move to the sidebar's foot | Step 14 |

### How the steps are worked

- **One step, one branch, one small pull request, one owner**, as
  [Contributing](CONTRIBUTING.md) requires. The pull request names the
  authoring model and harness and the reviewing model. `main` changes only
  through a pull request with passing checks.
- **Order.** 10, then 11. After 11, four lanes can run at the same time;
  inside a lane the steps run in order.

  | Lane | Steps | Owns |
  | --- | --- | --- |
  | Shell | 14 → 15 → 16 → 22 → 24 | `ui/mod.rs` layout, `tabs.rs`, `status_line.rs`, `panels.rs`, `work_view*`, `this_turn.rs`, `conversation.rs`, `changes.rs`, `commit_panel.rs`, `turn_review.rs`, `commits.rs`, `file_view.rs` |
  | Sidebar | 17 → 18, both after 14 | `ui/navigation.rs`, `plait-client/src/navigation.rs`, a new `ui/overview.rs` |
  | Conversation | 19 → 20 → 23 | `ui/live_conversation.rs`, `tool_card.rs`, `turn_records.rs`, `markdown.rs`, `selection.rs`, `plait-client/src/folding.rs`, `tool_view.rs`, `transcript.rs` |
  | Message box | 21 | `ui/thread_controls.rs`, `thread_files.rs`, `composer/`, the `approval` function in `live_conversation.rs` |

  Steps 12 and 13 follow 11 and touch only what they name. Steps 20 and 21 can start in parallel with step 15. Before either merges,
  rebase onto merged step 15 to wire and verify its panel controls. Step 25 follows
  every other step; step 26 follows 25.
- **Shared files.** `ui/mod.rs`, `ui/theme.rs`, `ui/actions.rs`,
  `ui/snapshot.rs`, `ui/settings.rs`, `ui/appearance.rs`, and
  `plait-client/src/preferences.rs` are edited by several lanes. Keep each
  edit there to the lines the step needs, add new scenes in a new file under
  `ui/snapshot/`, and rebase before opening the pull request. A lane does
  not restyle another lane's files; step 11 has already moved every file to
  the new tokens.
- **Paths** below are under `crates/plait/src/ui/` unless they name a crate.
- **APIs.** Check GPUI's source at the pinned revision before using an API
  named here (box shadows, the pressed style, timed SVG transformation,
  bundled fonts, font features, measured lists).

Every step is done when:

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, and `cargo test --workspace` pass.
- State and its transitions live in `plait-client` with unit tests and no
  GPUI; the desktop crate only presents them.
- Test scenes for each new state are added under `snapshot/` at both window
  sizes (1380 by 860 and 900 by 600), with at least one in the light
  default, and images from `bash scripts/snapshots.sh` are in the pull
  request. `every_view_draws` passes, so no accessibility node is doubled.
- **The native app was built and looked at**, in a wide and a narrow window,
  in the dark and light defaults, with a pointer and with the keyboard, and
  the pull request says what was seen. Scenes do not replace this.
- Every new control is built on `theme::control`, has a visible focus
  state, an accessible name, a keyboard path, and hover text when disabled.
  No shipped view shows sample data.
- `bash scripts/bench-frames.sh` shows the cases the step names no slower
  than `main` beyond run-to-run noise, measured on a quiet machine, and the
  pull request gives both numbers.
- The [guide](docs/GUIDE.md) and [shortcut list](docs/SHORTCUTS.md) match,
  and [verification](docs/VERIFICATION.md) lists anything not checked.
- No change was made to the protocol, to state the host stores, to
  permissions, or to Git writes. A new device preference is optional, is
  read leniently, and a preferences file saved before it existed still
  loads, with a test that proves it.

### 10. Record the decisions

Documentation only. This page; the motion rule in `PRODUCT.md`; and in the
roadmap, the rebuild under Now and the [items that need
agreement](#needs-agreement) under Proposed. Steps 11 to 26 follow it.

### 11. Tokens and controls

The change every later step stands on. It moves no layout.

- **Palette.** In `plait-client/src/theme.rs`: add `strong`, `raised`, and
  `faint` to `Palette`; add `STILLWATER_DEEP` with the dark values in
  [Tokens](#text-and-surfaces) and Stillwater's accents, and make it
  `DEFAULT_DARK`; change `STILLWATER`, `PLAIT_DARK`, and `PLAIT_LIGHT` as
  the Themes table says; extend `derive()` for Base16 themes, including the
  darker navigation ground. Keep every existing role and its meaning.
  `raised_hover` stays the hover of a raised surface. `primary_hover` is not
  needed once Primary hovers by opacity; remove it.
- **Tests.** Replace `every_shipped_theme_keeps_text_readable` with the
  bands: for each shipped theme, on Background, Text 9.5 or more, Secondary
  5 to 7.5, Hint 3.5 to 4.7; Hint 3 or more on Panel, Raised, and
  Navigation; Text at least 1.35 times Secondary and Secondary at least
  1.35 times Hint in ratio; every accent 3
  or more on Background, Panel, and Raised; Navigation darker than
  Background. Keep `the_dark_text_is_softer_than_near_white`.
- **Controls.** In `theme.rs`: the corner constants; the three button kinds
  with the pressed style; `Tone::Selected` unchanged; the segmented control,
  chips, tags, and key hints at the sizes in [Tokens](#shape-elevation-and-size);
  two helpers, one for the floating shadow and one for the box shadow, each
  choosing its values from the palette's `light` flag.
- **Floating surfaces.** The palette, pickers (`model_picker.rs`, the
  permission and thinking pickers, the branch picker), menus
  (`navigation_menu`, the machine menu, the tab list), the settings modal,
  toasts, and the image overlay take the raised fill, a 1-point control
  outline, their corners, and the floating shadow. Application Settings uses
  Background behind its raised cards from step 57.
- **Tones.** Go through every view once and set each text to the tone its
  role has in the table, including ages, counts, and paths to Hint,
  decoration to Faint, and titles and selected items to Emphasis. Replace
  each text-only button with a Standard or Quiet button. Make the one
  primary action of each built view Primary: Send, `Allow once`, `Commit`
  when a commit is possible, `Update`. Make `Discard…` Quiet in coral.
- **Files:** `plait-client/src/theme.rs`; `theme.rs`, `appearance.rs` (the
  theme list gains Stillwater Deep), and small edits wherever a tone or a
  button kind is set.
- **Scenes:** a new `tokens` scene that draws every role as a swatch with
  its name, the four text tones on each surface, and each button kind at
  rest, hovered, pressed, focused, and disabled, in the dark and light
  defaults and in two Base16 themes. Every existing scene changes; say so
  in the pull request and attach the ones that show a floating surface.
- **Bench:** all cases; this step must not add cost.
- **Done when** the bands hold for every shipped theme; no view has a
  text-only button; a menu, the palette, a toast, and the settings modal
  visibly float in the native app in both defaults; an older preferences
  file that names Stillwater still opens in Stillwater.

### 12. Interface font

Skip this step if D4 is declined; nothing later depends on it.

- Bundle IBM Plex Sans Regular, Medium, and SemiBold under `assets/fonts/`
  with its license and a provenance note, and load them at startup. Check
  each face loaded before drawing with it, as the code font does.
- A device preference, `interface_font` (`plex` or `system`), read
  leniently, with `Interface font` in Settings → Appearance beside `Code
  font`. Use it where `.SystemUIFont` is set (`mod.rs`, `tabs.rs`).
- Set the sizes and weights of [Type](#type) through named constants in
  `theme.rs`, and turn on tabular figures where numbers change in place.
- **Scenes:** `interface-font-plex` and `interface-font-system` of a
  conversation, the sidebar, and Settings → Appearance.
- **Bench:** e1 to e3 and c1 to c5.
- **Done when** both choices draw at both window sizes with no clipped or
  truncated label that fit before, and a preferences file without the key
  loads as `plex`.

### 13. Running mark

- A new original SVG, the open ring, in `assets/`, and `theme::running_mark`
  that draws it at a size and turns it with `Svg::with_timed_transformation`
  using `TimedTransformation::rotation`. Under Reduce Motion it draws
  still. Do not use `with_animation` for the mark. That path requests an
  animation frame and re-renders the owning view on each frame.
- Use it wherever a working state is drawn: thread rows, tabs, the state
  line under a running turn, and a running tool row.
- **Scenes:** `running-mark` (still, as scenes are), in the sidebar, a tab,
  the state line, and a tool row.
- **Bench:** e1 to e3 with a thread working must match `main`: the mark may
  not cause a view to re-render. Say how that was checked.
- **Done when** it turns in the native app at a steady rate while idle CPU
  stays where it was, and stands still under Reduce Motion.

### 14. Sheet, sidebar foot, no status line

- **Root layout** (`mod.rs`, `Plait::render`): the window's fill is the
  navigation role. The content column (the workspace bar, notices, and
  content body, for now) is drawn as the sheet: 8 from the top, right, and
  bottom, 12 corners, the background fill, a 1-point border. With the
  sidebar hidden the sheet fills the window. The tab row stays above for
  now, on the navigation fill, and loses its bottom border.
- **Sidebar** (`navigation.rs`): no right border; the three action rows at
  30 high as [specified](#top-strip-and-action-rows--planned-step-14); the
  foot row with the machine control, `Update`, and Settings, moved from
  `status_line.rs` with their menu, states, and accessible names.
- **Status line:** removed from the root layout. `next_needing_me` moves to
  `navigation.rs` with its action; `activity()` and `machine_activity` stay.
  Delete `status_line.rs` when nothing in it is used. The counts it showed
  are not redrawn: the sidebar's cards and `Needs you` already say them.
- **Resize** (`panels.rs`): the sidebar's default becomes 288, and 236 when
  the window is under 760 wide; its limits stay 200 to 480.
- **Scenes:** `sheet` (sidebar shown and hidden), `sidebar-foot-connected`,
  `-connecting`, `-offline`, `-update`; retire the `status-*` scenes.
- **Bench:** d1 to d7.
- **Done when** the sheet's corners are clean at all four corners with the
  panel of step 15 not yet present; the machine menu, Update, and Settings
  work from the foot by pointer and by keyboard; Next Thread Needing Me
  still works; and dragging the sidebar's top strip moves the window.

### 15. Panel

The largest step. It moves three built views into one container and changes
none of their content.

- **Model** (new `plait-client/src/panel.rs`, no GPUI): per tab, `Panel {
  open, kind: PanelKind { Changes, Files, History }, fill, scope: {
  ThisTurn, Uncommitted }, recorded }` with `toggle`, `open_on(kind)`,
  `close`, `set_fill`, `select_scope`, and the rule that a sheet under 1020
  wide forces fill; plus the width rule (half; at least 360; the
  conversation at least 420) as a pure function with tests for each limit.
  Kept in the tab's session while the window is open, where Work view's
  state is kept today.
- **Drawing** (new `panel.rs`): the tab row, the divider and its drag
  (`panels.rs`: the `Inspector` entry becomes the panel's, with the new
  limits, saved as the device preference `panel_width`; `inspector_width`
  is no longer read), and the
  three tabs, which draw `work_changes` (`changes.rs`), `file_view`, and
  `history_view` (`commits.rs`) at the panel's width. The Changes bar is as
  [specified](#panel--planned-step-15): it gains the turn's heading, `Undo`
  or `Redo`, and `Latest` from `this_turn.rs`, and loses a toolbar by
  putting the scope switch, totals, and handoff in one row and the stage
  and discard actions in the next.
- **Attached** where the inspector is attached today
  (`live_conversation.rs`, `conversation.rs`, `new_thread_view.rs`): change
  only those lines in the conversation lane's files.
- **Retired here:** This turn and the working-tree fallback (`this_turn.rs`,
  `inspector()`), `shows_inspector`, the `WIDE_WINDOW` rule, and
  `hide_inspector`, which is no longer read. `show_earlier_turn` now opens
  the panel on Changes for that turn.
- **The view switcher**, until step 16 removes the bar: `Changes`,
  `History`, and `Files` open the panel on that tab, and `Conversation`
  closes it. The `Chat │ Work` switch and the This turn toggle are removed
  from the bar; Work view is no longer reachable from chrome.
- **Actions** (`actions.rs`): the titles and targets in [Keys](#keys).
- **Scenes:** `panel-closed`, `panel-changes-turn`, `-changes-turn-earlier`,
  `-changes-uncommitted`, `-changes-staged`, `-no-record`, `-files`,
  `-history`, `-fill`, `-narrow` (forced fill), `-dragged`, and
  `-older-host`; retire the `this-turn-*`, `inspector-hidden`, and
  `panels-resized` scenes.
- **Bench:** a1 to a4, b1 to b4, f1, f2, and d1 to d7.
- **Done when** each tab opens by its control and its key; `Review` and a
  file on a closing line open the right recorded diff; Undo refuses exactly
  where the closing line does; the commit bar shows only on `Uncommitted`;
  two tabs keep different panel states; the divider drags and resets and the
  width survives a restart; under 1020 the panel fills and its close control
  returns to the conversation; and Find acts on whichever side has focus.

### 16. Header

- One row in the sheet (`mod.rs`, `Plait::header`, rewritten) replaces the
  workspace bar and the tab row: the title form and the tabs form as
  [specified](#header--planned-step-16), the state pill, and the panel
  toggle. `workspace_switch` and `work_switch` are no longer drawn.
- **Tabs** (`tabs.rs`): `tab_row` is no longer a window bar. The sidebar
  toggle moves to the sidebar's top strip, or to the header when the sidebar
  is hidden, with the traffic-light inset logic (`LIGHTS_INSET`,
  `FULLSCREEN_INSET`). The tab strip, overflow control, and New tab draw
  inside the header in the tabs form, as pills; `tab_control` drops the
  state word and the top accent bar and keeps the mark, title, and close
  control. `measure_tabs` measures against the header's free width.
- **Preference:** `thread_tabs` (`show` or `hide`, default `hide`), lenient,
  with `Thread tabs` in Settings → Appearance. In the tabs form the project
  and branch chips draw under the message box through `environment()`.
- **Window drag:** the header's empty space, through `window_drag`.
- **Scenes:** `header-title`, `-title-narrow`, `-tabs`, `-tabs-overflow`,
  `-working`, `-approval`, `-failed`, `-no-sidebar`, `-full-screen`,
  `-worktrees`, `-draft`; move the `tabs-*` scenes to the tabs form.
- **Bench:** d1 to d7, and the twenty- and three-hundred-tab scenes' cases.
- **Done when** the window has no bar above the header; with tabs hidden,
  every tab key and the tab list still work and closing the open tab shows
  the one before it; with tabs shown, reorder, overflow, close, and New tab
  work in the header; the title and chips truncate, never wrap; the state
  pill agrees with the sidebar card at every state; and the window drags,
  zooms, and enters full screen from the header in the native app.

### 17. Thread cards

- **Rows** (`plait-client/src/navigation.rs`): a `Card` view of a thread
  with its lines already decided (state, word, title, the thread's own
  branch when `lists().worktree` knows it, harness, model name, age) and the
  order within a project, with tests for each state and for the order.
- **Drawing** (`navigation.rs`): the group label row and the card as
  [specified](#project-groups--planned-step-17), replacing `host_thread_row`
  and `thread_mark`. Cards have two or three lines, so `tree()` moves from
  `uniform_list` to a measured list; keep one entity per thread, not cached,
  as today, so accessibility nodes are kept. Keep rename, menus, the
  `Archived` tag, drafts, and the accessible name.
- **Scenes:** `cards-states` (every row of the state table), `-worktree`,
  `-selected-hover`, `-rename`, `-archived`, `-folded`, `-missing-project`,
  `-many` (300 threads in six projects), `-narrow`; retire `sidebar-states`
  and the `navigation-*` scenes they replace.
- **Bench:** d1 to d7, and a new case that scrolls the 300-thread sidebar.
- **Done when** no card draws a line it has no data for; the list scrolls
  300 threads at the frame cost of today's list or better; selection, hover,
  rename, both menus, and the keyboard path through the tree work; and
  VoiceOver reads a card as its title, state, and unread activity.

### 18. Every thread

- **Model** (`plait-client/src/navigation.rs`): `Overview { focus }` with
  the grid's order (projects, then the sidebar's order), `move_focus` by
  direction for a given column count, and the three counts, all tested. It
  reads the thread list and `needs_attention`; it makes no request.
- **Drawing** (new `overview.rs`): the bar and the grid as
  [specified](#every-thread--planned-step-18), drawn in the sheet in place
  of the header and content while open. Columns come from the sheet's width.
  Rows of cards are virtualized.
- **Wiring:** `needs_me_row` opens and closes it and shows selected while it
  is open; the `navigation.attention` filter and its branch in
  `ensure_navigation_rows` are removed. A new action, `view.overview`,
  Cmd-Shift-E. Opening a card calls `open_thread_tab`. Selecting a thread in
  the sidebar closes it.
- **Scenes:** `overview`, `-focus-moved`, `-approval`, `-all-idle`,
  `-empty`, `-one-project`, `-many` (300 threads), `-narrow`, `-no-sidebar`.
- **Bench:** a new case opening and closing it with 300 threads, and d1 to
  d7.
- **Done when** it opens from the row, the key, and the palette; arrow keys,
  Enter, Escape, Home, and End work with no pointer; the counts match the
  cards on screen; a thread changing state changes its card without the
  view being reopened; and no host request is made by opening it.

### 19. Bubbles

- **Preference:** `turns` (`bubbles` or `line`, default `bubbles`), lenient,
  with `Turns` in Settings → Appearance.
- **Drawing** (`live_conversation.rs`): `live_message`, `message_author`,
  `live_stream`, and the strand functions take the style. Bubbles as
  [specified](#bubbles--planned-step-19): no labels, no strand, no ring or
  node; the padding of `live_event` becomes the spacing given there. The
  line as built. Folded earlier turns (`folded_turn_row`) in each style.
- Selection, copy, Find marks, links, and images work the same in both: a
  request's text is still one selectable owner.
- **Scenes:** `bubbles`, `-long-request`, `-images`, `-streaming`,
  `-folded-turns`, `-find`, `-selection`, `-narrow`, and `turns-line` with
  the same content; keep `message-roles-*` under the line.
- **Bench:** c1 to c5 and e1 to e3 in both styles.
- **Done when** a request is told from a reply at a glance in both defaults;
  selecting across a request and a reply copies the same text as today; the
  accessible names still say who wrote each; switching the setting redraws
  the open conversation without losing its scroll position.

### 20. Folded work and the closing line

- **Model** (`plait-client/src/folding.rs`, `tool_view.rs`): a finished
  turn's rows between its request and its final reply form one fold, with
  the rules [above](#folded-work--planned-step-20): outcome `Finished` only,
  never a running turn, opened by Find and by the person, the setting off
  shows the individual work rows. In either state, `Runs::plan` keeps the
  latest five calls for each request outside the earlier-steps disclosure. The fold's label is the
  summary `summary()` writes today. Tests for each rule, for a turn with no
  work, for a turn whose final reply is not loaded, and for steered turns.
- **Preference:** `fold_finished_work`, optional, default on, with `Fold
  finished work` in Settings → Appearance → Advanced.
- **Drawing** (`live_conversation.rs`, `tool_card.rs`): the fold row and
  its opened body. Folded rows keep their list entries at zero height, as
  folded tools do, and opening keeps the activated row in place, as opening
  a folded turn does.
- **Closing line** (`turn_records.rs`, `record_line`): as
  [specified](#closing-line--planned-step-20). The state word on every
  closed turn; `N files` with totals opening the list; `Undo` or `Redo` and
  `Review`. `Review` and a file call into the panel of step 15. The
  older-host line (`turn_record`) is restyled and otherwise unchanged.
- **Scenes:** `work-folded`, `-opened`, `-failed-open`, `-running`,
  `-no-work`, `-find-inside`, `-setting-off`; `closing-line-finished`,
  `-files-open`, `-many-files`, `-failed`, `-stopped`, `-undone`,
  `-undo-refused`, `-no-files`, `-narrow`, `-older-host`.
- **Bench:** c1 to c5, with a 3,750-row conversation.
- **Done when** a finished turn reads as request, one row, answer, closing
  line; a failed turn shows all its work; Find reaches a match inside a fold
  and opens it; opening a fold does not move the page; a long thread scrolls
  as fast as before; and Undo from the closing line behaves as today.

### 21. Message box, changed files, approval

- **Box** (`thread_controls.rs`, `message_box`): the fill, outline,
  corners, box shadow, and focus ring; the settings row's controls at 24
  with the hover fill; Send as the primary button and Stop in coral; queued
  rows restyled. No control, lock reason, or notice is dropped.
- **Strip** (`thread_files.rs`, `thread_files_card`): drawn joined to the
  box as [specified](#changed-files-strip--planned-step-21), closed at
  first; its rows open the panel on `Uncommitted`.
- **Approval** (`live_conversation.rs`, `approval`, and where the composer
  stack is laid out): the card as [specified](#approval--planned-step-21),
  in the box's place, with `Reply instead`. Whether the box is drawn is
  state on the thread's workspace (`thread_workspace.rs`), reset when the
  approval is answered. The composer entity is kept alive while not drawn.
- **Scenes:** `box-idle`, `-focused`, `-running`, `-queued`, `-wrap`,
  `-locked`, `-mode-differs`; `strip-closed`, `-open`, `-many`, `-hidden`;
  `approval-command`, `-edit`, `-protected-paths`, `-mcp`, `-reply-instead`,
  `-narrow`; keep the `composer-v3-*` scenes passing.
- **Bench:** e1 to e3 while typing.
- **Done when** a draft typed before an approval arrives is still there
  after it is answered, and after `Reply instead`; both approval keys work
  with focus anywhere in the window and with the repeat guard; IME
  composition does not submit; the strip's counts match Changes; and the
  box's shadow does not cost a frame while the conversation scrolls.

### 22. Git step

- **Model** (`plait-client`; `sync` moves there from `commit_panel.rs`
  unchanged): `next_git_step(changes, staged, sync) →
  None | Commit | Publish | Push | Pull` with a blocker text, tested for
  each row of `sync` and for a dirty tree.
- **Drawing** (header): a primary button, 24 high, labelled with the step.
  `Commit…` opens the panel on Changes, `Uncommitted`, with focus in the
  commit message; it writes nothing. `Publish`, `Push`, and `Pull` run the
  operation the commit bar runs, with the same blockers; a blocked step is
  disabled with the blocker in hover text. With nothing to do it is not
  drawn. It is not drawn for a plain folder.
- **Scenes:** `git-step-commit`, `-publish`, `-push`, `-pull`, `-diverged`,
  `-clean`, `-plain-folder`.
- **Done when** the label always agrees with the commit bar's sync row, no
  Git status is read that was not already read, and each operation reports
  its result as it does from the commit bar.

### 23. Quote selection

- With a selection inside one reply, `Quote selection` shows beside `Copy
  message`, and the action `conversation.quote_selection` is in the palette.
  It appends the selected text to the draft as a quote, one `> ` per line,
  then a blank line, and focuses the draft. It never sends.
- **Files:** `selection.rs`, `live_conversation.rs`, `composer/draft.rs`,
  `actions.rs`; the quoting as a pure function in `plait-client` with tests
  (several lines, a selection across blocks, a selection inside code).
- **Scenes:** `quote-selection-button`, `-in-draft`.
- **Done when** it works by pointer and by key, keeps an existing draft and
  its caret, and the draft's unsent revision is preserved.

### 24. Remove Work view

Skip this step if D5 is declined.

- Remove `work_view.rs`, `work_view/header.rs`, the split tree and its
  operations in `plait-client/src/panes.rs`, their tests, and the `work-*`
  scenes. Keep `pane.next` and `pane.previous` on the panel. Remove
  `pane.split_right`, `pane.split_down`, and `pane.close` from menus and
  the palette; a saved key for one of them is kept in the file and does
  nothing.
- **Done when** nothing refers to Work view, the guide and shortcut list no
  longer describe it, and a keymap that names a removed action still loads.

### 25. Inspect and close out

- Build the release app and go through every view on this page in the dark
  and light defaults, at a wide window, at half a display, and at the
  narrowest size, by pointer and by keyboard, with VoiceOver on for the
  sidebar, the header, the approval, and Every thread. Fix what it shows,
  each fix as its own small pull request.
- Run `bash scripts/bench-frames.sh` for all cases against
  `v0.1.0-preview.80` and record both in [verification](docs/VERIFICATION.md).
- Update the README pictures, the [guide](docs/GUIDE.md), and the
  [shortcut list](docs/SHORTCUTS.md); mark the parts of this page Built;
  empty [Built today, to be replaced](#built-today-to-be-replaced); close
  [#130](https://github.com/mostlyheath/plait/issues/130) or say what is
  left.

### 26. Motion, measured

Not started until step 25 is done and a number says it is affordable.

- An animation in GPUI re-renders the view that owns it, and every view
  above it, each frame; most of the window is one view today. Measure first:
  a spike that animates the panel's width over 160 ms and reports the frame
  cost with `bench-frames.sh`, at a 120 Hz budget of 8.3 ms.
- If it fits: the panel opening and closing (160 ms, ease out), a menu or
  picker appearing (120 ms, opacity only), a fold opening by the person's
  action (140 ms). Nothing that happens without the person's action
  animates. All are skipped under Reduce Motion and while a drag is under
  way.
- If it does not fit, the fix is smaller views, and cached views lose their
  accessibility nodes at the pinned revision. Stop and write up the choice
  instead of shipping motion that drops frames.

### Steps 27 to 36: machines and automations

Agreed on 2026-12-01. These follow the rules in [How the steps are
worked](#how-the-steps-are-worked) and the done list above it. They do not
wait for steps 25 and 26. Steps 28 to 31 and 33 are presentation only.

| # | Decision | Agreed |
| --- | --- | --- |
| D8 | Naming this Mac | By its host name, with `This Mac` beside it where there is room |
| D9 | A tint for a machine | The person's choice per machine in Settings → Machines, `None` by default |
| D10 | Reading this Mac for suggestions | Host aliases in `~/.ssh/config` and the Tailscale app's machine list, read locally |
| D11 | Links to machines not in the window | Kept, to show each machine's state and counts in the machine menu |

### 27. Record the decisions

Documentation only: the two sections above, these steps, and the roadmap.

### 28. Name the machine

- The header's machine chip, the message box's machine chip, and the window
  title, as [Naming the machine](#naming-the-machine--built-step-28) says.
  The same name in all three and in the sidebar.
- **Scenes:** `machine-chip-*` for this Mac and a remote machine, with the
  sidebar shown and hidden, at both window sizes, one in the light default;
  the message box with a long model name at the narrow size.
- **Done when** a window with its sidebar hidden names its machine in the
  header and the message box, and the title names this Mac.

### 29. Switcher at the top

- Move the machine control as [Switcher at the top](#switcher-at-the-top--built-step-29)
  says. The machine menu opens under it; its keys and focus return are
  unchanged.
- **Scenes:** the sidebar connected, connecting, and offline, at 288 and at
  236, and the menu open from the new place.
- **Done when** `machine.switch` opens the menu from the top, focus returns
  to the control, and the foot holds only `Update` and Settings.

### 30. Machine tint

- A `tint` on a saved machine, optional and read leniently; a row of
  swatches per machine in Settings → Machines; the drawing in
  [Tint](#tint--built-step-30).
- **Tests:** a preferences file saved before the key existed still loads;
  each swatch keeps 3:1 on the three grounds in both defaults.
- **Scenes:** two tinted machines and one with none, in both defaults.

### 31. Automation card

- The card in [Card](#card--built-step-31): the thread's mark and word,
  the schedule in words on line 2, `Started` for an accepted run, and the
  card menu.
- State and words live in `plait-client/src/automations.rs` with tests; the
  card reads the thread list the sidebar already has.
- **Scenes:** a card for each thread state, paused with a reason, preparing,
  failed, and the open menu.

### 32. Automation runs

- A receipt's request ID is its turn's; the answer and its limits are in
  [Automations](docs/AUTOMATIONS.md#a-receipt-and-its-turn). The `Runs`
  list in [Runs](#runs--built-step-32) uses it.
- Rows, counts and time wording live in `plait-client/src/automations.rs`
  with tests. The zone's rules are read with the automation's detail, off
  the render thread.
- **Scenes:** the list closed and open, at both sizes and in both themes.

### 33. New automation form

- The form in [New automation](#new-automation--partly-built-step-33).
  Next-run times first, and built: the Guide's [Automations](docs/guide/automations.md) has
  promised them since the form was built. The order, the read-back, the
  suggested name and the machine in the header are built too.
- **Tests:** next-run times against the host's schedule tests, across a
  daylight-saving change in both directions and for a zone that is not the
  device's.

### 34. Add a machine

- The sheet in [Add a machine](#add-a-machine--built-step-34), built from
  the connection probe, the install probe, and the installer that exist.
  The sheet is built; its checks and words live in
  `plait-client/src/machine_add.rs` with tests.
- The suggestions are built; reading and matching live in
  `plait-client/src/machine_suggestions.rs`, tested as parsers.
- `Rename…` and `Edit connection…` are built on a saved machine's row in
  Settings → Machines, in its `⋯` menu since step 50.
- Reading `~/.ssh/config` and the Tailscale machine list is bounded, runs
  on the background executor, follows no `Include` outside the person's
  `.ssh` folder, and is tested as a parser.

### 35. Machine menu

- The menu in [Machine menu](#machine-menu--built-step-35), and the links
  it needs. State for each saved machine lives in `plait-client`, keyed by
  the machine entry, with guards against a reply from an older link.
- **Bench:** launch and thread switching, with three saved machines, are no
  slower than `main`.

### 36. Every machine in one sidebar

Specified in [Every machine in one sidebar](#every-machine-in-one-sidebar--built-step-36),
and built in these steps, each its own pull request. None changes the
host or the protocol.

- **36a. What a link keeps. Built.** A link keeps its host's identity,
  projects, worktrees, threads and what is unread, not only their counts
  (`machine_links::Rows`), and `machine_links::hosts` turns the kept rows
  into what `projects::group` groups. No view reads them yet.
  **Tests:** two entries to one host are one machine; a machine that
  stops answering keeps its last rows; a link that ends takes its rows
  with it.
- **36b. The grouped sidebar. Built.** Projects and threads of every
  machine, with the machine named after a project and badged on a card;
  activating another machine's thread moves the window and opens the
  thread once that machine lists it. `plait-client::elsewhere` matches
  what the links list to the window's projects; the sidebar builds it
  again only when a link's rows, the window's workspace or its projects
  change, and not at all with one saved machine. **Scenes:**
  `sidebar-every-machine` (one project on three machines and a project
  only on another), `sidebar-machine-not-answering`,
  `sidebar-machine-card-menu` and `sidebar-machine-opening`, at both
  sizes in both defaults. **Left for later steps:** a project only on
  another machine has no `New thread on <machine>` control until a draft
  can choose its machine (36e); the sidebar's thread shortcuts step
  through the window's own threads only; `Needs you` still counts the
  window's machine (36d).
- **36c. The filter. Built.** The device preference `listed_machine` now
  chooses all machines or the window's own in the machine menu
  ([step 56](#56-one-machine-control)). **Scenes:** `sidebar-filter-all`,
  `sidebar-filter-machine`, `sidebar-filter-menu`.
- **36d. Needs you. Built.** The sidebar's count is the window's own
  threads that need the person plus those of every other listed machine,
  so it follows the filter. A machine that is not answering counts for
  nothing, as in the machine menu. The overview shows what waits
  elsewhere in its own part, `On other machines`, above the window's
  cards: up to six, each with its machine badge, each opening on its
  machine in one press. The overview's grid and its own counts stay the
  window's machine's, and so does `Next Thread Needing Me`.
  **Scene:** `overview-other-machines`.
- **36e. A draft chooses its machine. Built.** In a draft with more than one
  saved machine, the message box's machine chip opens a list of the saved
  machines; choosing one is the machine menu's switch, with the draft's
  project and words kept to open once that machine lists its threads
  (`DraftWish`). The project's folder there comes from the copies
  `plait-client::elsewhere` already matched (`copy_on`), so nothing new is
  read. A project only on another machine
  has its `New thread on <machine>` control. **Scenes:**
  `draft-machine-picker` and `draft-moved-machine`.
- **Bench:** the sidebar's rows are built no slower than `main` with one
  machine, and thread switching on the window's machine is unchanged with
  three. Not yet measured.

### Steps 37 and 38: the shared language

Agreed on 2026-12-03. Plait and Sidelit keep one design language, held in
[Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md).

| # | Decision | Agreed |
| --- | --- | --- |
| D12 | Where the shared language lives | In the Stillwater repository; this page keeps what is Plait's alone |
| D13 | The light default | Stillwater Light, as the dark default is Stillwater Deep. Plait Light stays selectable |
| D14 | Documents | Plait reads, asks, and edits source; editing the rendered page and web previews stay in Sidelit. See [Documents](docs/DOCUMENTS.md#plait-and-sidelit) |

### 37. Record the decisions

Documentation only: the note at the top of this page,
[Shared with Sidelit](#shared-with-sidelit), these steps, the roadmap, and
[Documents](docs/DOCUMENTS.md).

### 38. Stillwater Light by day

Presentation only. The code has landed; the native app has not been inspected
with it, so this step is not yet Built.

- `DEFAULT_LIGHT` and `DEFAULT_LIGHT_NAME` in `plait-client/src/theme.rs`
  become Stillwater Light. A saved choice of theme is kept, Plait Light
  included.
- The Teal machine tint's light swatch moves from `#107070` to `#0c7a5e`. The
  old value was 18 channel steps from Stillwater Light's blue, which means
  running; a tint must not read as a state.
- **Tests:** unset preferences draw Stillwater Light by day; a preferences
  file that names Plait Light still opens in Plait Light; Stillwater Light
  keeps the [bands](#text-and-surfaces).
- **Scenes:** the light scenes change. Say so in the pull request and attach
  a conversation, the sidebar, and Settings → Appearance.
- **Done when** a new install on a Mac set to light appearance opens in
  Stillwater Light in the native app, and the [guide](docs/GUIDE.md) names
  the new default. Add a note to `changes/`.

### Steps 39 to 54: how much to show

Agreed on 2026-12-03 after a review that listed every element in 48 views;
D16 and D17 below are still assumed. These follow the rules in [How the steps are worked](#how-the-steps-are-worked)
and the done list above it. They are presentation only. Each step changes
only the views it names; nothing leaves the app unless a line says Cut, and
what is hidden stays reachable as
[How much to show](#how-much-to-show--planned-steps-39-to-54) says. The
order is the order of work: 39 first, then any order that suits, except that
49 comes before 50 and 51, and 54 is last. Each step also edits the earlier
section of this page that it changes, in the same pull request, so no part of
the page still describes what the step removed.

| # | Decision | Agreed |
| --- | --- | --- |
| D15 | How much is on screen | Agreed: the eight rules, and the changes in steps 39 to 53 |
| D16 | The Show switches | Assumed: Thread Models, Header Chips, Diagnostics, and Counts and Hints, each off by default and remembered. Changes the table above and step 39 |
| D17 | Calm | Assumed: nothing moves or asks for attention unless the person must act; a control that appears does not shift its neighbours; the top of what is read never moves |
| D18 | Where a new feature goes | Agreed: the palette and menus first, no new permanent control |

### 39. Show switches

- The four switches in [The Show switches](#the-show-switches), one optional
  boolean each in `plait-client/src/preferences.rs`, read leniently, with a
  test that a preferences file saved before they existed still loads.
- A check mark on a menu item, and a `Show` group in View built from the
  same table as every other item; the menu is rebuilt when a switch
  changes, as it is for Graph. Each switch has a palette entry.
- `view.toggle_diagnostics` keeps its ID and `Cmd-Shift-D` and becomes the
  Diagnostics switch: remembered, named `Diagnostics`, checked in the menu.
- Nothing is hidden yet; a later step puts something behind each switch.
- **Done when** each switch toggles from the menu, with a check mark, and
  from the palette, and Diagnostics from its key; the choice survives a restart; a changed switch
  moves nothing outside the thing it controls (Diagnostics is the only one
  that controls anything yet); the [guide](docs/GUIDE.md)
  and [shortcut list](docs/SHORTCUTS.md) list them.

### 40. Changes panel: the count, Open, and the old view

Views: Changes, in the panel.

- The uncommitted count is said once, in the Changes tab's number. `This
  turn` keeps its own count, which is a different number.
- A Markdown file has one `Open` button. Files opens it in the view
  remembered for that file, and has `Rendered` and `Source`.
- The older full-width Changes view is Cut. No route in the app presented
  it: every way to Changes opens the panel. The view and its second branch
  control, repository path, `Refresh` button, `Read in N ms`, and `index` or
  `worktree` word on every row are removed from the code; the tests, scenes,
  and bench case that drew it draw the panel. `Cmd-R` and the palette's
  Refresh Git Status stay.
- **Done when** a repository with three changed files shows `3` once under
  Uncommitted; a Markdown file shows one `Open`; no code draws a Changes
  view outside the panel, and the scenes and bench cases that used it draw
  the panel.

### 41. Files, History, Worktrees, and Graph

Views: Files tab, History tab, Worktrees, Graph.

- Files: `N lines · size` moves to hover on the name. `Find`, `Open File…`,
  and `Finder` leave the header, and `Check Links` leaves its bar, for their
  keys, the menus, and the palette; `Editor` stays as the one visible way to open in an editor.
- History: the branch name goes; the header has it.
- Worktrees: the heading, which repeats the tab title, goes. The size bar,
  build output, and `Warm` or `Cold` move to hover. The counts `N changed ·
  N not pushed · N kept only here` become the head label and the `Removable`
  word. `Refresh` moves to the palette. The sort buttons draw quietly.
- Graph: the heading and `Refresh` go; the node count is under Counts and
  Hints.

- **Built.**
  - **Files.** The header holds the file's
    name, its folder, the note when there is one, and `Editor`. The line
    count and size are the name's hover text and its accessible label. `Find` is `Cmd-F` (View menu, palette) and
    acts when the panel is the focused pane, as it always has by key. `Open
    File…` is `Cmd-P`. `Show in Finder` is in the File menu and the palette,
    and works on the same file as `Editor`. `Check Links` is in the File menu
    and the palette, where it is off with its reason unless a rendered
    document is open; the action now also does nothing in Source, where its
    results could not be seen. The empty "No file open" view keeps its
    `Open File…` button, the one thing to do there.
  - **History.** The branch row is gone. The header names the branch from
    760 wide (unless thread tabs replace it), and an open thread's message box
    does beside the panel. Where neither does (a panel that fills the sheet,
    or no thread open, in a window under 760 wide or with thread tabs), the
    list keeps its branch row.
  - **Worktrees.** The heading and `Refresh` are gone; the view keeps an
    accessible name. `Refresh Git Status` (`Cmd-R`, palette) already reads the
    worktrees when they are on screen. `N changed`, `N not pushed`, and `N
    kept only here` are in the head row's label (the last is new there, when
    above zero); the detail's counts line is gone, and the full counts stay in
    the hover text of the word under the title (`Removable`, or the host's
    reason), with build output and `Warm` or `Cold`. The size bar is Cut: the
    split of source and build output is the hover text of the size on each
    head row. Everything that moved to hover is also in an accessible
    description, of the head row or of the word. A tooltip does not open on
    keyboard focus, so a sighted keyboard user does not see these; neither
    gets a tab stop of its own for text that would not show. The sort
    buttons, the `branch · from base` line, and commit rows draw in the subtle
    tone; the selected sort is told by the stronger text, not a fill. `Open`,
    `Finder`, `Terminal`, and `Remove` stay as buttons: the detail has no menu
    to move them to, and `Show in Finder` acts on the open file, not on a
    worktree.
  - **Graph.** The heading and `Refresh` are gone; `Cmd-R` and the palette read
    the graph again, as they did for the worktrees. The node count draws
    under Counts and Hints. The strip holding `N unlinked` and `Showing first
    500` draws only when one of them is true, so a graph with nothing to say
    has no empty band. It sits at the foot, so it appears or goes when a read
    changes those two without moving anything above it.
- **Done when** each header above holds only what the lines leave; every
  removed action is still in the palette or on its key; each hover item also
  shows on keyboard focus.

### 42. Approval card

Views: Approval card.

- The harness's `is waiting` line is Cut; the card being there says so. The
  card's own question says what is asked; the tool row's tag, the state line
  above the card, and the header's wording stop repeating it, so the wait is
  said once and not four times in a row.
- The plain summary leads. The exact arguments follow it, drawn as the
  command where it is one and not as JSON. `Reply instead` draws quietly.
- **The exact arguments stay in view.** This step changes order and wording
  only. It does not change what can be approved or how; see
  [the host contract](docs/HOST.md).
- **Done when** a card for a command and a card for an edit each show the
  summary first and the whole call below it with nothing folded; the wait is
  said once, on the card;
  the approve and deny controls and their keys behave as before.

**Built.**

- The `Pi is waiting` line at the right of the card's question is Cut. The
  question is the card's one statement that it waits.
- The state line above the card (`Waiting for your approval`) draws no words.
  **Exception:** its node stays, with the line's height, so the card
  arriving moves nothing, and the words stay in the row's accessible name.
- The tool row's `Needs approval` tag is Cut. The row keeps its name and
  subject, and its accessible name still says the call needs approval.
- **Exception:** the header's `Needs approval` and the sidebar's `Approve`
  stay. They tell a person who is not looking at the card, and the header's
  wording is the step-43 rule for the states that always show.
- The card's order is the question, the host's summary, the exact call, the
  risk and the protected paths, then the choices. The summary is the host's
  description, not the call, so the call is drawn at the same weight
  directly under it, in the code font at full contrast.
- A call whose only argument is a plain one-line `command` is drawn as that
  command. **Exception:** every other call keeps the host's JSON as sent: any
  second argument (a working directory, a time limit), a repeated key, a
  command with a newline, tab, backslash, or any character outside printable
  ASCII (controls, zero-width and bidirectional marks, lookalike letters), or
  space at either end. The
  host writes those as visible `\uXXXX` escapes inside the JSON; drawing
  the command would decode them into the characters they stand for, and a
  newline drawn as a line break cannot be told from a long line that wraps.
  Another harness's details are text the host already wrote, and are drawn
  as sent.
- The box still scrolls past 140 points tall, as before. Nothing is folded
  behind a control, and nothing is shortened.
- `Reply instead` was already a quiet button; it is unchanged.
- The summary and the call are accessible text, and the scenes and a test
  pin them (`approval-command`, `-edit`, `-narrow`).

### 43. Header and the panel's frame

Views: Header and tabs, Review panel frame.

- The machine chip is always the header's first chip, with the sidebar open
  or hidden ([step 55](#55-the-machine-inside-the-thread)). The project chip
  shows only when the sidebar is hidden, or with Header Chips (View → Show,
  no key). With the sidebar open the selected row names the project.
  **Exception:** the project chip stays where the sidebar does not name what
  is on screen: Worktrees, Linear issues, and the Graph (no row stands for
  them), and a thread whose row is not listed (its project is folded or
  hidden, or the thread is archived). The
  branch chip is not part of this step. The message box, which carries the
  project and branch where the header does not, follows the same rule and
  keeps its branch.
- The `Working` pill shows only when the end of the conversation is out of
  view, that is, scrolled away from, covered by the panel, or not loaded yet, and sits before
  the other controls on the right so it grows into free space and moves
  nothing. Approval pending, failed, and interrupted still show in the
  header always. This narrows item 1 of
  [What makes it Plait](#what-makes-it-plait) for that one state, and the
  step edits that item to say so. The sidebar card and the running mark at
  the end of the conversation still say it.
- `Commit…` is outlined (the filled-raised tone with an edge, the same one
  the commit box uses when it cannot act), and it is absent while the panel
  is open on Changes and drawing the commit box, where the same button is.
  **Exception:** with the panel on Files or History, or on Changes → This
  turn with a recorded turn, no commit box is on screen, so the header keeps
  it. `Cmd-Shift-C` is unchanged. Publish, Push, and Pull stay as they
  were, filled, because they are the one next step; the sync row in the
  commit box does not replace them in the header. The panel toggle is the
  last control in the row, so it does not move when the button before it
  comes or goes.
- The panel's own close button is gone wherever the header has the panel
  toggle, at both widths, including under 1020 wide where the panel covers
  the conversation: the header toggle and `Cmd-L` close it. **Exception:**
  with no thread open (Home, a new thread) the header has no toggle, so the
  panel keeps its `×` there.
- **Done when** a window with the sidebar open always shows the machine chip
  and shows no project chip until the switch is on; the pill appearing moves
  nothing; the panel closes from the header toggle and `Cmd-L` at both
  widths, with exactly one close control visible; with the sidebar hidden
  both chips show.

### 44. Sidebar, Every thread, and Home

Views: Sidebar, Every thread, Home.

- The model line under each thread is under Thread Models and on hover, so a
  thread is one line.
- `Needs you` is dim and has no number at zero; with someone waiting it is
  sand with the count.
- The `also on <machines>` note on a project row moves to its `⋯` menu and
  a tooltip.
- The Automations section shows only when there is an automation.
- The sidebar toggle, `Find anything`, `Open project…`, and Settings draw
  quietly; each has a key and a menu item. They were already drawn so
  (ghost tone, key hints only on hover or focus), and step 44 left them.
- Every thread: its own `Find` and `New thread` go; the sidebar's do the
  same, and with the sidebar hidden the keys, the menus, and the palette do.
- Home: the row of project, machine, and branch goes; the header and the
  sidebar say them. `New threads use <model>` stays as one quiet line,
  because nothing else on Home says the model.
- **Done when** each thread in a sidebar with no automation is one line and the
  Automations section is absent, and with Thread Models on the model line
  returns; `Needs you` at zero carries no number; both
  buttons are gone from Every thread and still work from the sidebar.

### 45. Message box, New thread, and the changed-files strip

Views: Message box, New thread, Changed-files strip.

- The machine leads the message box's settings row ([step
  55](#55-the-machine-inside-the-thread)). The project and branch chips under
  the box go where the header shows them, and stay while thread tabs replace
  the header's chips; the machine is not repeated under the box.
- `42% context` shows at the level where the box already turns it sand, and
  on hover.
- The agent mark draws quietly.
- New thread: the title stands alone, without the sentence the chips
  already answer. The protection note moves to a chip's tooltip.
- Strip: the word `Uncommitted` is Cut, since the strip shows only
  uncommitted files. The totals and the folded file names draw quietly.
- **Done when** the machine is named once on a connected window with its
  sidebar open; a new thread says where it starts only in its chips; a draft
  can still switch machine; a thread below the sand level shows no
  percentage, and hover shows it.

### 46. Conversation

Views: Conversation, Turn record, Conversation banners.

- Where a turn record is drawn, the state line under the last message does
  not repeat it: the line shows while a turn runs, and the record says how it
  ended, so `Finished` is said once.
- The running mark stays where it is: the state line's marks the turn and a
  running tool row's marks that call, one among several, so they are not the
  same fact. The header pill and the sidebar row are other surfaces.
- A history heading shows only while loading, failed, or reading older pages.
- Turn record: `· N steps` and `no files changed` go under Counts and Hints,
  and the steps are in the record's tooltip. The older style of record, `N steps · edited …`,
  stays as the line for a turn the host has no record for (an older host, or a
  turn with no record), reading as the newer one does: no step count unless
  Counts and Hints is on, with the count in its hover text. `Undo` on an earlier turn shows on hover or
  focus of the record; on the latest turn it stays on
  the closing line, as [What makes it Plait](#what-makes-it-plait) says.
- The author line, the reasoning toggle, a folded turn's counts, and the
  tool facts' counts draw quietly. A count said in the Changes tab is not
  said again.
- **Done when** a finished turn says how it ended once, with a record; no step
  count or zero-file line shows by default and both return with Counts and
  Hints; `Undo` is reachable by keyboard on every turn and visible on the
  latest.

### 47. Changes panel and commit box

Views: Changes panel, Commit box, Turn review.

- The file count is said once, in the tab's number, and the `+A −R` totals
  once, in the header toggle.
- `Open in editor` is said once, by the Files header, the key, and the
  palette.
- `Unstaged · Staged` shows only when a file has both. Hunk headers are
  drawn in the hint tone and brighten under the pointer: a header is also the
  line that parts the hunks, and a row of a virtualized list cannot show on
  keyboard focus, so it is not hidden.
- The line-number hint is under Counts and Hints, and otherwise shows the
  first time the panel opens in a run of the app.
- The commit box offers `Stage all` when something is unstaged and `Unstage
  all` when something is staged, the first at the left of its row and the
  second at the right, so neither moves when the other goes. `Fetch` and the
  sync note draw quietly. The
  result note leaves after five seconds, without animation, and keeps its row
  so nothing moves. A failure stays, and so does the note after a discard,
  which carries `Undo`: that button is the only way back, so it stays until
  the next Git action.
- Turn review: `Refresh` goes to `Cmd-R` and the palette. (Built before this
  step: the recorded view has no Refresh button, and `Cmd-R` rereads it.)
- **Done when** a file with only unstaged changes shows no staging switch and
  one `Stage all`, a file with both shows both; the hint shows on the first
  open in a run and not again until Counts and Hints is on; a plain result
  note is gone after five seconds, and a failure or an `Undo` is not.

### 48. Automations, Linear issues, machines, and updates

Views: Automations in the sidebar, Automation thread header, Automation
form, Linear issues (list, one issue, new or edit, the line in a thread),
Machine menu, Add a machine, Updates.

- Automation header: the schedule and last run are on the sidebar card, so
  the header shows only the next run. `Edit` and `Delete` are in the card
  menu, and `Edit` and `Refresh automations` get palette entries.
- Automation form: the schedule is read back once, under `When`; the summary
  box that repeats it goes, and its Name field stays. Also Cut: `Nothing is scheduled until you press
  Create`, which the button names say. `Create and run once now` is in the
  Create button's menu.
- Linear issues: `Refresh` gets a palette entry; `Edit` and `Open in Linear`
  join one `⋯` menu on the issue; label chips show on hover and focus; the
  attachments list is Cut, since `Open in Linear` covers it.
- Machine menu: the search field shows only when the list is long enough to
  need it; the step states the number. Updates: the idle status note goes.
- **Built (Linear issues, machine menu, updates).**
  - **Issue `⋯` menu.** `Edit` and `Open in Linear` are in one menu on the
    issue, made from Settings' row menu (`settings::MenuEntry`,
    `settings_menu`, `menu_anchor`). The button is a tab stop named `Actions
    for <identifier>` and opens on a click, Return, or Space; Escape closes
    the menu alone and returns focus to it. It is drawn at rest, unlike a
    row's `⋯`: it is the only way to either action and there is one in the
    view. `Edit` is left out when the host cannot write or the issue cannot be
    edited, and is held while its text is being read, as the button was.
  - **Label chips.** They keep their place at opacity 0 and show while the
    pointer is over the issue or focus is inside it, so nothing shifts. They
    are not controls. Status, priority, and assignee are separate text and
    stay drawn. The list rows carry no labels, so the list has nothing to
    hide.
  - **Attachments.** The line is Cut.
  - **Refresh.** `Refresh issues` is a palette entry, listed while the host is
    connected and the active tab is the issues view, and held when the view is
    blocked by something a read cannot fix (offline, signed out, an older
    host). The view draws `Refresh` only after the list failed to load. A
    link that could not be read keeps its `Try again`.
  - **Linked-issue line in a thread.** Unchanged: `Open in Linear` is the
    line's only control, so a menu of one would add a click.
  - **Machine menu.** The find field shows when more than 8 machines are
    saved, the number Settings → Providers uses; the count is of the saved
    list, never of the rows kept by a filter. With 8 or fewer there is no
    field, the menu itself takes focus, and the arrow keys, Return, and
    Escape work as before. Where the field shows it still has focus first and
    typing filters.
  - **Add a machine.** Read against the rules; nothing plainly applies. The
    footer note and the button's tooltip are the only two statements that
    nothing is saved, and only one is drawn. The connection options are
    already folded away.
  - **Updates.** Already done by step 49: the idle foot line draws no note,
    and a note appears only for a person's own check, an offer, or a failure.
    A test now holds it.
- **Done when** the schedule is stated once on the form, once on the card,
  and the header shows only the next run; each moved action is in a menu or
  the palette and reachable by keyboard; a window with one machine shows no
  search field in the machine menu, and typing still searches where it shows.

### 49. Settings: six pages and Advanced

Views: Settings frame, New threads, Agents, Linear, Appearance, Editor,
About.

- Settings has six pages: Agents joins New threads, Linear joins Providers,
  and About becomes a line at the foot, from which the notices and the
  update check stay reachable.
- The connection line (`<machine> connected · protocol N`) shows only when
  the host is not connected or is connecting; `Reconnect` and the recovery
  guide show with it.
- Fonts and sizes, folding, theme files and the theme lists, the naming
  model, build caches, and agent paths go in an `Advanced` section, closed
  by default.
- Help is one line per setting, said once for a section. `Each thread can
  change these under its message box` is one sentence at the top of
  Defaults.
- The changed-files row goes from Appearance; View → Toggle Changed Files
  stays and writes the same preference.
- **Built.**
  - **Pages.** New threads, Providers, Machines, Keyboard, Editor,
    Appearance. Each agent has a card under Agent harnesses on New threads, below Defaults; the
    Linear key is a section of Providers, below the providers. A route that
    named the Agents or Linear page lands on New threads or Providers, and
    the Linear routes (the Linear issues view, Project settings) scroll to the
    Linear section. Settings no longer opens on a tab named in a route to
    About: `Check for Updates` and the sidebar's `Update` open Settings on the
    page it was last on, and the foot line shows the result.
  - **Foot line.** One line under every page: `Desktop <version> · <revision>
    · built <time> · protocol N` (no protocol while disconnected), `Third-party
    notices`, and `Check for Updates`. Nothing else shows until a check ran
    or a release was found: `No newer signed release is published` appears
    only after the person's own check (a launch check that finds nothing
    stays silent), and an offer or a failed check shows its sentence and
    `Install <version> and Restart` beside the buttons. The check button
    stays in place and reads `Checking…` while it runs.
  - **Connection line.** Drawn only when connecting or disconnected, with
    `Reconnect` and the recovery guide, the red error, and one sentence:
    `The installed host normally starts at login; Reconnect does not restart
    it.` `Closing Plait does not stop accepted work` is gone from here; the
    thread view says it when the host is down.
  - **Advanced.** One section at the foot of New threads, Machines, and
    Appearance, closed every time Settings opens and not saved. It is
    absent where it would be empty: Machines has it only on a connected host
    that keeps build caches, and Providers, Keyboard, and Editor have none.
    Under it: on New threads, the naming model and each agent's `Choose…`,
    `Enter path…`, and `Use PATH`; on Machines, build caches; on Appearance,
    the theme files (the Base16 note, `Open themes folder`, `Reload`), the
    interface font, the code font, the code size, `Fold earlier turns`, and
    `Fold finished work`. Closing it cancels a path being typed and a
    pending `Clear idle caches`; an open path editor keeps it open.
  - **Agents.** The list asks the host when Settings opens (not on a
    palette-opened setup, which already returns the list); the palette entry
    `Refresh agent harnesses` replaces the button. Each card opens with the harness mark,
    its name, and one state word, with a mint dot when it needs nothing and a
    sand dot when it does; a harness that works reads `Ready` even when it is
    newer than Plait has tested. What the host said about it, its version, install
    path, and protection are the hover text of the row and its accessible
    description. The install line is one sentence and `Terms` stays beside
    `Install`. A harness that needs setup keeps the host's note in view, since
    it says what will be downloaded or why the last try failed. No other row
    has a description of its own.
  - **Help.** `Each thread can change these under its message box` is once,
    at the top of Defaults; the default model says `Existing threads keep
    their own`; the model's `provider/id` is the button's hover text and
    description in place of a second line. What naming sends is the toggle's
    hover text and description. Authentication is said once, in the Providers
    intro, under a line counting signed-in models.
  - **Changed files.** The Appearance row is gone. View → Toggle Changed
    Files reads and writes `hide_changed_files`, as before.
  - **Exception: the theme lists.** The light and dark lists stay visible in
    Appearance. The step wanted one theme control per mode with the lists
    under Advanced, but the app has no light picker to reuse: the only
    candidate is the command picker, which would be heavier than two short
    lists. A scheme file that would not load stays visible too, since it is a
    diagnostic.
  - **Editor.** Its two help lines stay beside the file and terminal choices,
    now grouped in one card (step 57).
  - **Exception: Linear's `Reveal`, `Hide`, and `Replace key`.** Left as
    they are; moving them would add a menu for one control each.
  - **Exception: the default permissions rows.** Each harness's default mode
    keeps the mode's own sentence as its help, since it is the only place a
    mode is explained before a thread uses it.
- **Done when** Settings opens on six pages with a green line on none; each
  setting that moved is under Advanced and still works; `hide_changed_files`
  is still read and written by the View item, and Advanced starts closed.

### 50. Settings lists

Views: Settings: Machines, Providers, Keyboard.

- A machine row's `Use` goes, since the machine menu switches; `Rename…`, `Edit
  connection…`, `Remove…`, and the tint swatches are in the row's `⋯` menu.
  Build caches is under Advanced (step 49).
- A provider row's `Sign out`, `Edit`, `Check`, and `Remove` are in its `⋯`
  menu; `Reload providers` gets a palette entry. `Find a provider` shows only
  for a long list; the step states the number.
- Keyboard: `Clear`, `Reset`, and `Reset all shortcuts` are in a row menu
  and a menu by the search field.
- **Built.**
  - **The `⋯` button and its menu.** One `⋯` button and one menu for the
    three pages, made from the sidebar's row menu (`row_menu_panel`,
    `open_row_menu`, `dismiss_row_menu`) and its hover-or-focus button
    (`settings::row_actions_button`, `settings::MenuEntry`). The button has
    its space in the row always and only its opacity changes, so nothing
    shifts. It is a tab stop named `Actions for <name>`, is drawn when its
    row is hovered, when it has focus, and while its menu is open, and opens
    its menu on a click, Return, or Space. Escape closes the menu alone and
    returns focus to the button; choosing an entry closes the menu first, so
    an entry that opens a field or a sheet has the last word on focus. An
    entry that was a disabled button is a disabled entry. A click on a menu
    that hangs past the Settings panel does not close Settings. Tab moves
    through the entries; the sidebar's menu has no arrow keys, so neither
    does this.
  - **Lists.** Step 57 groups the rows of each machine, provider, or shortcut list in one card.
  - **Machines.** The row is the name, its address line, and `⋯`. `Use` is
    gone: the machine menu at the top of the sidebar lists every saved
    machine in every state the button had (connected, not yet connected,
    connecting, a failed switch with `Retry`, and a window whose host is
    gone with `Reconnect`), and choosing the machine that is being
    connected to from another row cancels that switch, as the button did.
    `Rename…`, `Edit connection…`, and `Remove…` (still asked first, in the
    row) are in the menu for a saved machine other than this Mac and are
    held while a switch is in progress, as they were. `Tint: None` and the
    eight swatches are in every machine's menu. The row keeps the tint
    in view: its swatch before the name, and `· <Name> tint` on the address
    line, which is also the accessible text. The intro is one line.
  - **Providers.** A row keeps `Sign in` and `API key`, the controls that
    start a sign-in; `Sign out`, `Check`, `Edit`, and `Remove` are in its
    menu, with the names they had (`Sign out: <provider>`). A row with
    nothing to move has no `⋯`. `Reload providers` is a palette entry,
    listed while the host is connected and the host can reload. It stays on
    the page, beside `Add endpoint`, only after the list failed to load. The
    intro is one line, and still says the host keeps the credentials.
    `Find a provider` shows when the host's list has more than 8 providers.
    The count is of the whole list, not of the rows shown or matched, so
    the field neither appears nor goes while someone types or filters; if a
    reload shortens the list to 8 or fewer, the field and its text go
    together and nothing is filtered by text no one can see.
  - **Keyboard.** A row is its title, its key control, and `⋯`, whose menu
    holds `Clear` (held for a shortcut that keeps focus movement
    reachable) and `Reset` (held until the shortcut differs from its
    default). `Reset all shortcuts` is in a `⋯` menu in the search row.
    Opening any of these menus ends a recording in progress, since a
    recording takes every key.
  - **Exception: the search row's `⋯`.** The step wanted each `⋯` to wait
    for a hover or focus. This one is drawn at rest: it is the only route to
    `Reset all shortcuts`, and there is one of it on the page, so it is not
    repeated chrome.
  - **Exception: a custom endpoint's row.** The step wanted each row to keep
    a main control. Its `Check`, `Edit`, and `Remove` all moved and it has
    no sign-in or key to enter, so its row is its name, its state, and `⋯`.
  - **Exception: a row's own focus.** The step wanted the `⋯` button drawn
    when its row has keyboard focus. A Settings row is not itself a tab stop;
    its controls are. The button is drawn on hover, while it has focus,
    and while its menu is open, and it is the next Tab stop after the row's
    own control, so it is on screen as soon as Tab reaches it.
- **Done when** every moved button is reachable by keyboard from its row,
  the `⋯` button shows on hover and on focus, and each row shows its main control and the `⋯` button.

### 51. Project settings

Views: Project settings, Project settings: your agent.

- Build output (the approved directories, the custom path field and
  `Approve`, `Seed`, `Refresh`, and its help) goes under Advanced, closed by
  default.
- The `Worktrees` row goes; File → Worktrees and the sidebar's project menu reach
  them.
- Your agent: instructions, skills, and prompt templates go under Advanced,
  `Refresh` gets a palette entry, and a row's `Open folder` shows on hover and
  focus.
- **Built.**
  - **Advanced.** One section at the foot of Project settings, closed every
    time the page opens and for another project, not saved. It uses the same
    disclosure as Settings (`settings::advanced_section`). Under it: Build
    output (approved directories with `Remove`, `Approve`, the path field,
    `Seed`, `Refresh`, and its help), then the agent's Instructions, Skills
    (with `Show all N`), and Prompt templates. Problems, MCP servers, and the
    note that skills load only when commands are trusted stay on the page.
  - **Worktrees.** The row is gone. File → Worktrees (and the palette) open
    the active project's; the sidebar's project menu opens any project's, in
    every state, connected or not. From Project settings opened for a project
    that is not active, File → Worktrees targets the active project and that
    project's own sidebar menu reaches its worktrees.
  - **Refresh.** `Refresh agent setup` is a palette entry, listed while the
    host is connected and held during a read. The palette cannot open over
    Settings, so it is used from the workspace; it reads the project settings
    last opened for, or the active project's. Opening Project settings also
    reads again.
    The page draws `Refresh` only under a note saying a read failed.
  - **Open folder.** Keeps its place in the row at opacity 0 and shows on row
    hover and on its own focus; it is a tab stop with its name.
  - **Quiet lines.** The agent intro is one subtle line. The isolation
    sentence and the MCP intro were already in the subtle tone and are
    unchanged.
  - **Exception: keyboard focus of `Open folder`.** Drawn on focus by the
    same style as the `⋯` button; the test harness cannot read focus, so
    only its place in the accessibility tree and a still layout on hover are
    tested.
- **Done when** the page opens on the question of whether commands are
  sandboxed, with build output and the agent lists out of sight until
  Advanced is opened, and each moved item still works.

### 52. One name per thing

Views: none in particular; the words across the app and the guide.

- Approvals, permissions, and command policy are used in New threads,
  Project settings, each agent, the run settings, and the automation form for
  what may be one idea or two: when the agent asks, and whether commands run
  sandboxed. Decide which, then pick one word for each idea.
- The busy-checkout choice is `Continue separately` or `Wait` in a thread and
  `Own worktree`, `Wait`, `Cancel` in a draft. Pick one set of words. Write
  both choices into the Words table in Stillwater for apps, then use
  them on the control, in the menu, in Settings, and in the guide.
- **Done when** the Words table lists the chosen words, and each place named
  above shows them on its control, in its menu, in Settings, and in the guide.
- **Built.**
  - **Three ideas, not one.** The survey found three where the step named one.
    **Approvals** is when Pi asks before an edit or command: `Ask each time` or
    `Automatic`, in the Pi card in Settings → New threads, on
    a Pi thread's button and menu, on a Pi draft's chip, and on the automation
    form's chip. They replace `Ask before actions`, `Auto-approve actions`,
    `Approve each action`, `Automatic approval`, and the draft chip's `Ask` and
    `Auto`; the older-host line says the same two words. The thread button's
    accessible name is `Approvals: Ask each time`, and its menu and the two
    draft and automation menus are named `Approvals`; none says `Run settings`
    or `Permissions` for this idea any more.
  - **Command policy.** Whether a project's commands run `Sandboxed` or
    `Trusted` is the command policy everywhere; the strays (`Commands policy`
    in the guide, `each project's settings` under the Settings row, `Policy has
    not loaded`) now say so. `sandbox` stays where it names the mechanism.
  - **Permissions.** The word is kept only for Codex's and Claude Code's own
    modes, whose labels are the harness's. No Pi text says it, and no harness
    text says approvals.
  - **Busy checkout.** `Own worktree` and `Wait` in a thread and in a draft;
    `Continue separately` is gone. The confirm step in a thread keeps
    `Own worktree` and `Cancel`.
  - **Words.** The rows for the shared design language are in the pull
    request description.

### 53. The README

- The README fits one screen: what Plait is, one picture, how to get it, and
  a link to the [guide](docs/GUIDE.md). Everything else moves to the page
  that already covers it; nothing is written twice.
- Short literal sentences. No slogan that sets one thing against another,
  and no bold lead-in on every bullet.
- No behavior changes, and nothing is claimed that the docs or the code do
  not already say.
- **Built.**
  - **README.** A title, two sentences on what Plait is, the conversation
    picture, the system requirement, the DMG link and the Terminal install
    command, and four links: the guide, the documentation index, Contributing,
    and the security policy. It is about 125 words outside the code block.
  - **Where the rest went.** How it works, What you get, Get started, and
    the install notes were already in the guide (Install and updates,
    Machines, Models, providers, agents, and approvals, Changes, History,
    Files, and Worktrees, Turn records, review, and undo, Linear), the
    architecture page, and the walkthrough. The four extra pictures moved into
    the guide beside Approvals and command safety, Changes, History, Files,
    and Worktrees, Worktrees, and Settings. The not-an-IDE sentence moved to
    the top of the guide, and the note that Undo does not record ignored
    directories, nested repositories, or submodules, to Undo a run. The license
    notes for GPUI, Base16, and Stillwater moved to Originality and licenses in
    Contributing. Status points to Releasing, Verification, and Roadmap.
  - **Dropped.** The claims that several machines in one sidebar is next (the
    guide says the sidebar lists them) and that Plait is used daily to build
    itself. The checkout watcher claim is already in Architecture.
- **Done when** the README is under 200 words outside its code block, every
  link in it resolves, and each thing it used to say is on a page it links to.

### 54. Inspect and close out

- Build the native app and go through every view above in the dark and
  light defaults, wide and narrow, by pointer and by keyboard, with each
  Show switch off and then on. Check that nothing shown on hover is missing
  on focus anywhere in the app.
- Record what was seen in [verification](docs/VERIFICATION.md); update the
  README pictures and the [guide](docs/GUIDE.md); mark this section Built.
- **Done when** a record of what was seen, for each step from 39 to 53, is in
  verification, and every hover control in the app has been seen on focus.

### 55. The machine inside the thread

Agreed on 2026-12-05 after a review of mockups. A machine's tint is a small
fill or a glyph colour beside its name, never a strip along an edge.

- **No edge line.** The 2-point line in the tint along the top of the
  window (step 30) is removed. The tint stays on the header chip, the
  switcher glyph, the message box chip, and Settings.
- **Header.** The machine chip is always the header's first chip, with the
  sidebar open or closed; step 43 no longer hides it when the sidebar names
  the machine. It keeps its glyph, its tint fill, its hover text, and its
  menu. Below 760 wide the header still keeps the machine and drops the
  project and branch.
- **Message box.** The machine is the first item in the settings row, ahead
  of the harness, model and thinking: the machine glyph and name as a chip
  on the tint's fill (or the hover fill when untinted), in main text. It
  replaces `Runs on <machine>` in secondary text after the approval mode.
  In a draft with more than one saved machine it is the control step 36
  describes; otherwise it is a label. When the row is tight it shortens to
  the glyph before any control shortens.
- **Done when** no element draws a line in a machine's tint, the header
  chip shows with the sidebar open, and the message box leads with the
  machine.

**Built.**

- The window's top-edge line is gone. The header's machine chip no longer
  waits for Header Chips or for the sidebar to close; only the project chip
  does. Under 760 the header still keeps the machine.
- The message box's settings row starts with the machine on its tint fill,
  or the hover fill when untinted: a label in a thread, and the saved-machine
  picker in a draft with more than one. A tight row drops the name and keeps
  the glyph before the other controls shrink. The `Runs on` wording is gone.
- **Choice:** with thread tabs, the machine is not repeated in the row under
  the message box. The settings row's chip is the one machine; the project
  and branch stay below.

### 56. One machine control

Agreed on 2026-12-05. The filter row of step 36 grows unwieldy past three
machines and repeats the switcher, so the switcher at the top of the
sidebar becomes the only machine control.

- **No filter row.** The segmented `All` / machine row, and its menu button
  beyond three machines, are removed.
- **Sidebar shows.** The machine menu gains a part below its machines,
  titled `Sidebar shows`, with two radio items: `All machines` and `Only
  this window's machine`. It is the same device preference the filter
  wrote. `Only this window's machine` is the default, agreed on 2026-12-05:
  a window lists its own machine's threads until the person chooses `All
  machines`. Earlier builds saved nothing for `All`, their default, so a
  file with no choice loads with today's default; `All machines` is now
  saved explicitly. A saved choice of one machine loads as `Only this
  window's machine`. The part shows only
  when more than one machine is saved. Arrows reach both
  items from the search field, as they reach the rows.
- **Switcher hint.** While the person has chosen `All machines` and more
  than one is saved, the switcher's hint reads `All machines` in place of how the
  window's machine is reached; the hover text still says how it is reached.
- **Thread rows.** While the sidebar shows more than one machine, every
  thread row, the window's own included, starts with its machine's glyph,
  in the machine's tint or in hint text when it has none, so a row's
  machine reads before its title. Another machine's row keeps its name in
  the row's accessible description and hover text. With one machine listed
  rows have no glyph.
- **Done when** no filter row is drawn with any number of saved machines,
  the menu's `Sidebar shows` part switches between all machines and the
  window's own, the choice survives a relaunch, and rows carry their
  machine's glyph only when several machines are listed.

**Built.**

- The switcher holds both sidebar choices below the machine list. The
  arrow keys reach both radios from the search field.
- A fresh device, and a file from an earlier build that saved no choice,
  follow the window. `All machines` is saved explicitly as `null`, and a
  saved machine ID now follows the window.
- Once another machine is listed, each thread starts with its machine's
  tinted or neutral glyph. The connected switcher shows the scope and its
  hover gives the connection details. Connection progress and failures keep their status text.

### 57. Settings as grouped cards

Agreed on 2026-12-05. A Settings page read as one run of text with nothing
marking where one setting ends and the next begins.

- **Cards.** A section's heading and its one-line note sit above a card:
  the Raised-on-Background fill a step above the page, a 1-point border,
  a 10 corner radius. Each setting is a row inside the card, at least 52
  high, with a 1-point rule between rows and none above the first.
- **Rows.** The setting's name is in main text at medium weight; its help is
  one line in hint text below it; its control is at the row's right,
  centred on the row. Space between rows is larger than the space between a
  name and its help.
- **Agents.** Each harness is its own card. Its first line is the harness
  mark, its name, and its state word with the state dot at the right; its
  settings are rows under that line: Pi's `Approvals`, Codex's and Claude
  Code's `Permissions`. The sentence `These apply to Pi threads…` goes,
  since the card says whose setting it is.
- **Names.** On New threads, `Default harness for new threads`, `Default
  model for new threads` and `Default thinking for new threads` become
  `Harness`, `Model` and `Thinking`, and each harness's `Default permissions
  for new threads` becomes `Permissions`. Their accessible names keep the
  full sense: `Default harness for new threads`, and so on.
- **Everywhere.** Every Settings page uses the same section and row, so
  Providers, Machines, Keyboard, Editor, Appearance and Advanced change with
  it. A list (machines, providers, shortcuts) is one card with a row per
  item.
- **Done when** every Settings page draws its sections as cards with rules
  between rows, and the agents are one card each.
- **Built.**
  - All six application Settings pages use bordered, 10-point cards. Rows are
    at least 52 points high, with dividers between adjacent rows. The open
    Advanced sections use the same cards.
  - Defaults shows `Harness`, `Model`, and `Thinking`. Each control still
    names its new-thread scope to assistive technology.
  - Each harness has a card with its status on the right. Pi contains
    `Approvals`, and harnesses with their own modes contain `Permissions`.
    Pi's card keeps its desktop preference available while the host list is
    unavailable. Its status appears when the host supplies it.
  - Project settings now uses the same grouped cards on the background fill,
    with a 16-point project header naming the machine beside it and the
    checkout folder below. Commands, New threads, Linear, and the open
    Advanced section (Build output) each sit in a card with loading, error,
    and retry states inside the card that owns them; the Pi agent card holds
    `Your Pi setup` with `Refresh`, `Instructions`, and foldable rows for
    `MCP servers` and `Skills and prompt templates` (plus `Problems` when
    present).

### 58. Pinned threads per project

Agreed on 2026-12-05 after a review of the mockup.

- **Project rows.** Pinned threads come first in the order they were pinned.
  A 1-point rule in the border colour separates them from the other threads.
  A small pin takes the place of the age. The accessible label says “pinned”.
- **Folded projects.** Pins stay visible. The count covers hidden threads only.
- **Actions.** The thread menu offers `Pin to <project name>` or `Unpin`.
  Cmd-Shift-P toggles the open thread’s pin. Archiving clears it.
- **Done when** every window connected to the host sees the same pins and
  activity leaves them in place.

**Built.** The host stores the pin and its time, and publishes changes to
connected clients. The sidebar updates after the host confirms the change.

### Steps 59 and 60: agents

Agreed on 2026-12-05 after a review of mockups, for
[#353](https://github.com/mostlyheath/plait/issues/353); the owner confirmed
D19 to D25 below the same day. These two steps
draw [Agents](#agents--built-steps-59-and-60). They follow
[How the steps are worked](#how-the-steps-are-worked) and its done list,
except its last line: the host contract changes, as the
[roadmap](docs/ROADMAP.md#harnesses-and-tools) agrees. The runtime, the
protocol types, and the client state come first, each in its own pull
request, as the issue lists them; step 59 starts once the host sends the
report.

| # | Decision | Agreed |
| --- | --- | --- |
| D19 | Where agents are drawn | Agreed: at the call in the conversation, in a list the state line opens, and as a count on the thread's card that opens into a line per agent; then an `Agents` tab in the panel. No strip above the message box: it would move the box's top edge and count the agents in a second place |
| D20 | The mark of a running agent | Agreed: a still blue dot, with the running mark on the one line that sums them. Changes the marks in every part of the section |
| D21 | An agent started by another agent | Agreed: a row under the one that started it, in the conversation and in the lists. The other choice is to show nesting only in the panel |
| D22 | The word | Agreed: `Agents`. `Runs` is taken by automations |
| D23 | How much of an agent's work | Agreed: what it was asked, its latest steps, and its result. No transcript |
| D24 | Kept, or live only | Agreed: the host keeps each agent with the thread's conversation, so a reopened thread still shows which ran and how each ended. An agent with no reported end is drawn without a state word |
| D25 | Background commands | Agreed: in the first build, with a harness's mark when the command is that harness's own program. An agent of another harness that Claude Code starts reaches Plait only as a command, so a build without commands would not show it. This widens [#353](https://github.com/mostlyheath/plait/issues/353), which left commands out |

### 59. Agents at the call, in the state line, and on the card

Views: Conversation, the header's `Working` pill, the sidebar's thread
cards.

- Build [At the call](#at-the-call--built-step-59),
  [The state line's list](#the-state-lines-list--built-step-59), and
  [On the thread's card](#on-the-threads-card--built-step-59), with the marks and
  words of [What an agent is drawn with](#what-an-agent-is-drawn-with).
- State lives in `plait-client` with no GPUI: which row an agent takes,
  what each line says, the counts, and the opened card's lines, with tests
  for a report that arrives late, twice, or never, and for an agent whose
  parent the client has not seen.
- The opened state of a card is an optional device preference, read
  leniently.
- **Scenes:** one agent; several at once; a nested one; a failed one; one
  with no reported end; a background command; another harness's agent with
  its mark; the state line's list open; a card closed and opened, with more
  than six agents; and a thread on a host that sends no report, which must
  match today's scene.
- **Measure:** the sidebar's rows with twenty threads that each have
  running agents, and a conversation with thirty agent rows, against
  `main`.
- **Done when** an agent appears while its call is still running and
  settles when it ends; an agent started by another is under it; several
  running agents show one running mark for agents in the conversation and
  one on the card, beside any a tool call has; a closed card never grows by itself; and a host without the report
  draws nothing new.

**Built.**

- Each reported agent has a 26-point conversation row that opens to its
  reported detail. Nested agents sit under their parent and running agents
  stay visible through the earlier-steps fold.
- The turn state and the header’s Working pill open the agent list. A
  thread card’s count opens up to six lines and an overflow count. The
  desktop remembers the open cards for each machine on this device.

### 60. The Agents tab

Views: Panel.

- Build [The Agents tab](#the-agents-tab--built-step-60), and add Show Agents to
  the View menu and the palette. Rows of the state line's list now open the
  panel on their agent.
- **Scenes:** a running agent selected; a failed one selected; a command
  selected; a thread with no agents, where the tab is not listed.
- **Done when** the tab is listed only for a thread with agents, selecting
  an agent shows what it was asked, its latest steps and its result, and
  the panel shows at most one running mark for agents.

**Built.**

- The Agents tab follows History when the thread has reported agents. It
  lists agents from all turns, newest turn first, with children under their
  parent. The selected row heads the reported prompt, steps, and result or
  ending note. A command opens to its command line.
- The selected running agent has one running mark on its newest running
  step, or on its row when no step is known to be running. Show Agents in
  View and the palette opens the tab. The turn’s floating list selects an
  agent there, and conversation rows still open in place.
