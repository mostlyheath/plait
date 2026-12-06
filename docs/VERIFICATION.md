# Verification

Automated checks cover important boundaries; they do not establish that every
installed-app interaction or live service works. Run checks directly from the
repository root. [CONTRIBUTING.md](../CONTRIBUTING.md) describes build
requirements and required checks.

## Automated suites

`bash scripts/check.sh` runs formatting, the acceptance script's windowless
checks, the headless dependency guard, Clippy, Rust tests, runtime type checks
and tests, and release builds. It installs runtime dependencies from the
lockfile without lifecycle scripts. On macOS it checks the workspace; on
Linux it checks `plait-client` and `plait-host`. Use
`bash scripts/check.sh --require-command-sandbox` on macOS to require the
real command sandbox tests. That gate fails on Linux while a containment
backend is unavailable.

Focused Rust checks on macOS:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

Rust tests cover parsers, protocol framing, state transitions and stale
asynchronous replies, recovery, Git reads and writes against temporary
repositories, checkout identity, leases, and filesystem edge cases. On Linux,
use `-p plait-client -p plait-host` in place of `--workspace` for Clippy and
tests.

For the runtime, first build `plait-host`, then run:

```sh
cargo build --locked -p plait-host
cd runtime
npm ci --ignore-scripts --omit=optional
npm run check
npm test
```

Runtime tests cover scripted host and agent behavior, approvals, cancellation,
recovery, dirty-file protection, records and undo, queues, worktrees, and
bounded output. macOS sandbox tests exercise real containment; Linux tests
cover trusted execution and refusal of sandboxed commands, not containment.
The runtime suite checks Pi streaming, file edits, SQLite reopen, and SIGKILL recovery with a scripted model.
Live Pi checks are manual.

## Scenes and native checks

Headless GPUI scenes use injected test state to exercise views and interaction
in wide and narrow layouts. Export them with:

```sh
bash scripts/snapshots.sh /tmp/plait-snapshots
```

The `naming-*` scenes cover disabled and enabled naming, an unavailable model,
and an older host, at wide and narrow sizes and in the light theme. Runtime
tests cover exact model selection, a keyless loopback endpoint, bounded inputs
and queues, deadlines, late replies after settings changes or manual renames,
and submission replay. Client tests reject replies and picker choices from a
previous host connection. These tests do not establish title quality from a
live local model or native settings interaction; those checks remain open.

The `bubbles` and `turns-line` scenes draw the same request and reply. Additional bubble scenes cover wrapping, narrow windows, attachments, streaming, folded turns, Find and selection. Headless tests check that both styles expose the authors and select the same text across their messages.

The `work-*` conversation scenes cover finished and running work, failure, a direct answer, Find inside a fold, and the appearance preference. The `closing-line-*` scenes cover outcomes, file lists, Undo refusal, a narrow column, and the older-host fallback. Native checks include opening work from the bottom of the conversation, following a recorded file through Review, and moving through the controls with the keyboard.

The `quote-selection-*` scenes show the action beside Copy message and the appended quote in the draft. A headless test activates the action with a pointer and a rebound key, checks the caret, and verifies that an acknowledgement for the earlier draft cannot clear the quote.

The `header-*` scenes cover the title and tabs settings, tab overflow, thread states, project views, drafts, and both traffic-light insets. Pixel inspection, native interaction and frame timings for the header are pending. Exercise tab shortcuts in both settings, reorder and close a tab with the pointer, and check truncation with a long title and branch. Check window dragging, the system double-click action and both transitions into and out of full screen with the sidebar shown and hidden.

macOS uses the app's text shaping and renderer offscreen; Linux uses its own
fonts and software rendering. Scenes do not validate the native window,
input, accessibility bridge, or live provider. Build and inspect the native
app after UI changes. With Accessibility permission already granted,
`bash scripts/smoke-macos.sh` exercises accessible controls in disposable
repositories. See [UI checks](../CONTRIBUTING.md#required-checks).

The `running-mark` scenes show the same resting ring in the sidebar, tab,
turn state, and running tool. Tests check that all four marks switch between
animated and still sprites when Reduce Motion changes and queue no view
redraw callbacks. On Macs with a Metal device, the test also compares the
visible starting poses pixel for pixel. The pinned GPUI rotation
test checks that a sprite advances while its owning view’s render count
stays constant. In a native
build, observe an active turn and toggle macOS Reduce Motion while it is
working. The ring should stand still with Reduce Motion on and resume
turning with it off.

`scripts/acceptance-macos.sh` drives a native window and collects observations.
It takes over the pointer and keyboard: do not run it while someone is using
the Mac. Its `--self-test` checks acceptance logic without driving a window.
Release CI runs native acceptance as an advisory job; it does not gate
publication. See [Releasing](RELEASING.md).

## CI

The Linux job runs the headless checks. The macOS check runs the workspace
and sandbox gate, Pi recovery tests, and release-script tests, as a Rust job
and a runtime job side by side; the required `check` passes only when both
did. On `main` it reuses a pull request's passing result for the same tree
(see [Releasing](RELEASING.md)). Release jobs
build and test packages, including an installed-package smoke check; the
separate native acceptance job is advisory. Consult the workflow files for
conditions and the checks for a particular change.

## Performance checks

The host-first speed check compares Git reads made directly with the same reads
made through a local host socket. `bash scripts/speed-check.sh [checkout]`
(a relative checkout path is read from the repository root) builds
`plait-host` and the `git_speed` example
(`crates/plait-engine/examples/git_speed.rs`) in release mode, starts a
disposable host with a temporary store, runs the example against the checkout
(this checkout by default), and stops the host. For status, diff (skipped on a
clean checkout), log, branches, and file reads it prints median and 95th
percentile times for each path and the difference between the two medians. It
exits nonzero if any read's difference is more than 20 ms. No result is
recorded here; see [HOST-FIRST.md](HOST-FIRST.md#workspace-and-git) for the
figures that document states.

`bash scripts/bench-frames.sh` measures headless CPU frame costs for generated
heavy scenes; `--debug` uses an unoptimized build. It excludes GPU
presentation, native input latency, and the installed app. It does not prove
that the application's frame or latency goals are met.

## Known gaps

- Rendered Markdown has narrow light and wide dark Linux scenes. The parser timing test uses a 1 MiB file. Scrolling frame times and native macOS inspection remain open.

- The message box, changed-files strip, and approval card have wide and narrow
  test scenes. Native focus, input-method composition, VoiceOver, and the cost
  of drawing the box shadow while typing and scrolling still need inspection.
- Headless tests cover all three bundled IBM Plex Sans weights, tabular
  figures, and switching between Plex Sans and System. They check that both
  font choices fit the Appearance controls at 1380 × 860 and 900 × 600.
  The `interface-font-*` scenes also show the conversation and sidebar at
  both sizes. Pixel review, native window inspection on a Mac without a
  separate Plex Sans installation, and frame benchmarks remain open.
- The shared controls draw a hollow 1.5-point blue inset focus outline.
  An offscreen Metal test uses Tab and checks the outline and surface pixels on
  Panel, Raised, and Navigation in both defaults. It requires a Metal device.
  Native visual review and the specified 1-point exterior gap remain open.
- The sheet and sidebar foot have headless scenes for both sidebar positions and for
  the update-available state. Native checks cover the sheet corners, window
  dragging, and the foot controls by pointer and keyboard. Those checks and frame
  measurements are pending.
- The machine menu's rows have a headless scene, `machine-menu-states`, with a
  machine that answers, one that does not, and the window's own, at both sizes
  in both defaults. Tests cover the link state (start, restart on an edited
  connection, end on removal or a move, replies from an ended link dropped,
  the back-off) and the host read against an in-process host, old and new.
  A test types in the menu's search field and checks the rows kept, the
  highlight, the no-match line, and focus returning to the control on Escape;
  typing through an input method is unchecked.
- Every machine in one sidebar has headless scenes from scripted links:
  `sidebar-every-machine`, `sidebar-machine-not-answering`,
  `sidebar-machine-card-menu` and `sidebar-machine-opening`, at both sizes in
  both defaults. One test checks the order of the cards across machines, the
  names after a project, a machine that stops answering, folding, the card
  menu, and that one press on a card starts the switch and opens the thread
  once the machine lists it. A second test chooses both sidebar scopes in the
  machine menu and checks which threads appear, the machine glyphs, and
  that a window with one saved machine has no scope controls
  (scenes `sidebar-filter-all`, `sidebar-filter-machine`,
  `sidebar-filter-menu`). A third checks that `Needs you` counts the listed
  machines, follows the filter, and that the overview's `On other machines`
  card starts the switch (scene `overview-other-machines`). A fourth checks
  that a draft's machine control lists the machines with the project's
  folder on each, that choosing one starts the switch and opens the draft
  there with its words only once the machine answers, that a cancelled
  switch drops it, and that one saved machine leaves a label (scenes
  `draft-machine-picker`, `draft-moved-machine`). The switch itself is simulated: nothing here was
  run against two real machines, and the time to build the sidebar's rows with
  several machines has not been measured.
  A test checks that a failed switch's reason and its two buttons sit under
  its own machine and in the arrows' path, and that a row opens to its
  details and its actions land where they should; the reason shown is a
  sample, not one a real connection gave.
  No link has been run against a real machine: an SSH link kept open for
  hours, a machine that sleeps and wakes, and a host that drops the
  connection mid-read are unchecked. The step's bench (launch and thread
  switching with three saved machines) has not been run; links start three
  seconds after the window opens and redraw only the open menu.
- The machine switcher at the top of the sidebar has headless scenes connected,
  connecting and offline, and with its menu open, at 288 and 236 wide in both
  defaults. Tests check that it is one row 30 high above `New thread` at the
  sidebar's width, that its menu opens under it inside the window, that a press
  and `machine.switch` open the menu with focus on the control, and that focus
  stays there when the menu closes. Not checked in the native app: the menu's
  shadow over the thread list, and VoiceOver's reading of the control.
- A machine's tint has tests for its colours (3:1 or more on Navigation,
  Background and Raised in both defaults and in every shipped theme, and apart
  from the five state colours), for a preferences file saved before tints or
  naming an unknown one, and for choosing and clearing one in Settings by
  pointer. Scenes `machines-tints` and `machine-tint-teal`/`-orange` were read
  at both sizes in both defaults. Not checked: the swatches under simulated
  colour-vision deficiency, a Base16 theme from the themes folder, and the
  absence of the former line along the top edge in the native window, where
  the title bar is.
- The machine chips in the header and the message box have headless
  `machine-chip-*` scenes for this Mac and a remote machine, with the sidebar
  shown and hidden, at both window sizes, under 760 wide, and one in the
  light default, and a `machine-chip-long-model-narrow` scene. Tests check
  their accessible names and that the message box leads with its machine.
  The native window title, the chip's hover text, VoiceOver, and frame
  measurements have not been inspected on a Mac.
- The Add a machine sheet has headless `machine-add-*` scenes at both window
  sizes: empty, with its options open, reaching, a refused key, a machine
  without Plait, installing, ready to save, and a direct Tailscale machine
  that did not answer. Tests check the accessible names, each refusal's
  words, that nothing is saved before the checks pass, saving with and
  without switching, and Escape. A scripted `ssh` checks the probe's options
  and the name it reads. No check ran against a real machine: reaching one
  over SSH, the 15-second limit, installing from the sheet, and switching
  on the link the sheet opened are unverified, as are the native sheet,
  its focus, and VoiceOver.
- The sheet's suggestions have a headless `machine-add-suggestions-*` scene
  and tests of the SSH configuration parser (patterns, quoting, `Include`
  inside and outside `~/.ssh`, links, the size, depth and count limits), the
  Tailscale list parser, a command that does not answer, and matching what
  is typed. Clicking a suggestion is checked to type it. The Tailscale list
  was read once by hand on Linux with the `tailscale` command; reading it
  from the Tailscale app on a Mac, and a real `~/.ssh/config`, are
  unverified.
- Renaming a saved machine and editing its connection have headless
  `machines-rename-*` and `machine-edit-connection-*` scenes. Tests check
  that an empty or taken name is refused, that Escape leaves a rename
  without closing Settings, that the entry and its name are kept when its
  connection changes, that nothing is saved before the machine answers at
  the new address, and that another saved machine's address is refused.
  Editing the connection of the machine in use, which moves the window to
  the new link, has not been run against a real machine.
- Sidebar card scenes cover the state words, the worktree branch, missing
  metadata, selection and hover, inline rename, both menus, archived threads,
  folded and missing projects, and scrolling 300 threads across six projects.
  Native inspection in both themes and widths, VoiceOver announcements, and
  comparison of the d1–d8 frame cases are pending.
- Automation cards have headless `automation-cards-*` scenes for each state
  of the automation's thread, paused with a reason, preparing, and a set-up
  that failed, with the card menu, the failed set-up's menu, and the delete
  prompt under a card. Tests check the accessible names, the latest-run
  words, and the menu's actions. Opening the menu by pointer and right-click,
  its focus return, VoiceOver, and both themes have not been inspected in the
  native app.
- An automation's runs have headless `automation-runs-closed-*` and
  `automation-runs-open-*` scenes at both window sizes and in both themes,
  with started, skipped and missed runs and turns that finished and failed.
  Tests check the accessible names, that a run opens its message, the wording
  of times across a daylight-saving change, and the count of runs not drawn.
  Runtime tests check against a real host that a receipt's request ID is its
  turn's, and that a plain folder keeps no turn record. The list has not been
  inspected in the native app, with VoiceOver, or against a host with a long
  history.
- The automation form's next runs are computed in the app by a copy of the
  host's schedule rules. Tests run the host's own schedule cases against
  it: each kind of schedule, a daylight-saving change in both directions,
  half-hour zones, and a zone that is not the device's. The form's
  `automation-form-*` scenes draw the line, and a test checks three times
  are shown and that a past one-time schedule says so. The two copies are
  kept alike by those shared cases, not by one implementation; the line has
  not been compared with a live host's `nextRunAt` or inspected in the
  native app.
- The automation form's read-back and suggested name have tests for each
  kind of schedule, both kinds of place, the time zone being named or left
  out, and names cut at a word. A form test checks the sentence and the
  machine in the header, that the form opens in Instructions, and that a
  typed name is kept when the instructions change. The form has not been
  used in the native app: tabbing through the new order, VoiceOver reading
  the sentence, and the name following live typing are unchecked there.
- The form's two places and its choice for a missed run have tests that a
  project and a worktree are one placement, that each choice sends one
  catch-up window, and that a saved window which is not the default opens
  Options. The `automation-form-options-*` scenes draw a plain folder with
  Options open. The choices have not been pressed in the native app, and no
  automation created with `Skip it` has been watched missing a run on a
  live host.
- **Create and run once now** has a test against a scripted host: no run is
  asked for while the automation is being set up, exactly one is asked for
  once it is active, and a plain Create asks for none. It has not been run
  against a real host, where set-up makes a worktree: the wait for set-up,
  the thread opening on its own, and the two-minute limit are unchecked
  there and in the native app.
- The form's lists for the time, minute, date and time zone have a test
  that opens each, searches it, chooses from it, types a value it does not
  hold, and checks a value that does not read is not offered. The
  `automation-form-time-list-*` and `automation-form-zone-list-*` scenes
  draw them. The time zone list is this device's zone database, read here
  on Linux; macOS's database has not been read by it, and the lists have
  not been used with a pointer or VoiceOver in the native app.
- Every thread has headless scenes for keyboard focus, pending approval, idle
  and empty lists, a single project, 300 threads, and both sidebar positions.
  Native pointer and keyboard checks in both themes and widths, VoiceOver
  announcements, and the d1–d7 and d9 frame checks are pending.
- The earlier desktop layout (sidebar, status line, message box, This turn,
  folded turns, and the former split layout) was released without inspection in the native app.
  Its scenes were rendered and looked at on Linux only. See
  [#130](https://github.com/mostlyheath/plait/issues/130).
- CI compares the entries named `plait-*` in the system temporary directories
  before and after the Rust, runtime and installed-runtime checks. A difference
  fails the check and names the affected paths.
- The macOS runtime check repeats the Codex device sign-in and automatic graph
  admission regressions ten times, along with the check that the flood fixture
  exits when its client disconnects. See [#128](https://github.com/mostlyheath/plait/issues/128).
- The installed-runtime suite runs only in a release build, so a break that
  only it catches is found when releasing, not at merge. Runtime tests that
  depend on macOS paths are not caught by Linux runs.
- Host rollback after the protocol 7 store change was tested by writing a
  store as an older host would, not by running a previous host binary. One
  recovery case after a rollback is known and open; see
  [#131](https://github.com/mostlyheath/plait/issues/131).
- A live remote check from macOS to a Linux host over both SSH and Tailscale,
  including a run continuing while the client is closed, remains open.
- Linux has no validated command sandbox. Trusted execution tests do not
  establish containment.
- Real provider sign-in, token refresh, and live-model behavior require
  account-backed checks; scripted suites do not contact providers.
- Installed-app acceptance still needs coverage of first launch on a clean
  Mac, native pointer and keyboard interactions, IME, full VoiceOver,
  notifications, and sustained streaming. Headless scenes cannot prove these.
- Real remote Git credentials, signed commits, checkout filters, and worktree
  runs need installed-app exercise. Automated repository fixtures do not cover
  every configuration.
- CI runs on macOS 26; behavior on the minimum supported macOS version needs
  separate validation. The desktop is not validated as a native Linux app.

Panel interaction checks cover opening each view, switching focus for Find, resizing and resetting the divider, reopening a tab, and returning to the conversation on narrow sheets. Check the saved width again after restarting the native app.

## Agents a thread starts

The checks below used a scripted Claude Code, not a real one.

Checked:

- The adapter turns the SDK's task events into agents and background
  commands, keeps an ended agent ended, and marks an agent `unknown` only
  when its process ended without a reported end (runtime tests
  `claude-agents`, `claude-runtime`, `claude-transcript`).
- The host stores agents in tables of their own, serves them only to a read
  that asks, and gives a read that does not ask exactly the reply it gave
  before. A store written before this opens and lists no agents; an older
  build still opens and writes the store; an agent running at a host restart
  reads `unknown` (runtime test `thread-agents`).
- The desktop decodes replies with and without the agent fields and sends
  the same request bytes as before to a host without `thread_agents_v1`
  (protocol and client tests).
- The conversation rows, the state line's list, the sidebar card and the
  `Agents` tab draw as designed in in-process scenes at 1380×860 and 900×600, dark and light. A
  host without the capability draws pixel for pixel what `main` drew.
- Frame cost of the sidebar with twenty threads and of a conversation with
  thirty rows, against `main`, on Linux.

Not checked:

- Anything against a real Claude Code: which optional task events the
  installed CLI actually sends, and whether a background agent or command
  outlives the run that started it.
- The native macOS app beyond the compile and test run in CI
  ([#451](https://github.com/mostlyheath/plait/issues/451)).
- A Codex or Pi thread's own agents. Only Claude Code reports agents in this
  version.

Set `PLAIT_SNAPSHOT_AGENTS_ONLY=1` for the in-process conversation, floating
list, and sidebar card scenes, and `PLAIT_BENCH_AGENTS_ONLY=1` for the
twenty-thread and thirty-row frame cases.
