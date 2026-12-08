# The craft lane and the chore lane

**Status: planned.** Nothing on this page is built. The direction, the four
milestones, and the build order below were agreed by the project owner on
2026-12-06, and their release versions on 2026-12-07. Each host contract
named here still needs its own agreement and independent review before code
that depends on it merges (see
[Contributing](../CONTRIBUTING.md)). Lines marked *Assumed* are defaults taken
until someone decides otherwise.

## Why

Agents are good at chores: small bug fixes, documentation pages, maintenance,
upgrades. Plait should take those off a person's hands, with as little
attention as each one needs. That is the **chore lane**.

The work that makes a product good is deciding exactly what you want. Handing
that to an agent tends to give an average result. Plait should give the person
sharper tools for it instead: pointing at the exact place, comparing real
alternatives, writing down their own taste, and being asked at the moments
that matter. That is the **craft lane**.

Plait is also used for work that is not an app: hardware, guides, demos, and
talks. Features for that kind of work are an **extension**: a person turns
them on, and they are off by default.

## The core

Every feature below is built from a small set of host primitives. Each one
gets a section in [Host contract](HOST.md), a capability flag, tests against a
real host, a speed budget, and an independent review. A client that does not
know a primitive keeps working; a host that lacks one is treated as an older
host.

| Primitive | What it is |
| --- | --- |
| **One operations surface** | A `plait` command that is a thin client of the host socket: the same operations, request IDs, and receipts as the app, and no more authority than the socket already gives any process running as the person. A run started by the host learns its own thread from its environment. A skill teaches agents to use it. |
| **Waits** | One stored record of "waiting for the person", with kinds: an approval, a question, and later a proposal. It survives a host restart, can be answered from any client or the command line, and is answered once, with one receipt. |
| **Anchors** | A stored pointer to a place: a file's line range, a passage in a Markdown document, a region of an image, or a span of a run's output. It keeps enough context to find the place after edits, or to say that it cannot. |
| **Runs and evidence** | A recorded run: the command, the machine and its facts at the time, bounded output, exit state, bounded artifacts, and a stable ID. It generalizes turn records and automation receipts. |
| **Checks** | A named check a project defines, a command or a model prompt, run after a turn, on a schedule, or on demand. Its result is evidence. This generalizes [Checks after a run](../DESIGN.md#checks-after-a-run). |
| **Machine facts and devices** | A machine reports facts (operating system, architecture, and the output of probes a project names) with the time they were read. A device is hardware reached through a machine, such as over adb or a serial port, with its own state and command policy. |
| **Siblings** | Several tries of one request, each with its own worktree and turn record, as nodes on the [thread graph](THREAD-GRAPH.md). Tries made one after another are [Attempts](../DESIGN.md#attempts); tries made at once are takes. |

## Features

Each feature follows Stillwater's design rules for apps. In particular, a new
feature gets no permanent control: it is reached from the palette and the
menus, and lives in surfaces that exist (the conversation, the message box,
the approval's place, the panel, the sidebar card, a document). New words are
proposed for Stillwater first.

| Feature | Lane | What a person gets | Built from | Switch |
| --- | --- | --- | --- | --- |
| Point and say | Craft | Notes pinned to a line, a passage, or an image region, collected in the message box and sent with the draft as one request | Anchors | Always on |
| Questions | Craft | An agent's own question shown where an approval is shown, for every harness | Waits | Always on |
| Takes | Craft | One request sent as several tries at once; compare them in the panel and combine parts | Siblings, anchors | Off by default |
| Taste | Craft | Turns checked against the project's `PRINCIPLES.md`; a repeated decline offered as a new principle | Checks, evidence, anchors | Off by default |
| Chore lane | Chore | Issues that start runs, a place to review the results, and results written back to the issue | Checks, evidence, waits | Per its contract |
| Boards | Extension | Hardware listed in the machine menu with its facts; threads that work on it | Machine facts and devices | Off by default |
| Guides | Extension | A guide's commands and expected output checked on real hardware; only changed steps are marked | Checks, evidence, anchors, facts | Off by default |
| Numbers | Extension | A figure in a document linked to the run that measured it, marked when it is older than the machine's current facts | Evidence, anchors, facts | Off by default |
| Demo ready | Extension | A demo's checklist of checks, and `Ready` or `Not ready` on its card | Checks, evidence, facts | Off by default |

### Questions in every harness

Today Plait declines Claude Code's question tool and asks the agent to put the
question in its reply. With waits, each harness's own way of asking becomes a
question:

- Claude Code: its question tool.
- Codex: its request for user input, and MCP elicitation it relays.
- Pi: a question tool that Plait provides, as it provides other tools.
- Agent Client Protocol agents: the question form, once Plait advertises it
  (see [ACP](ACP.md)).

The answer returns in each harness's own format.

### Point and say in documents

Plait has no web view, so where a person can point depends on the format.

| Format | In Plait | In Sidelit |
| --- | --- | --- |
| Code, plain text, diffs | Lines | — |
| Markdown | Passages in the rendered page | Passages, as today |
| HTML and MDX | Lines of the source | The rendered page |
| Images | Regions | — |

Rendered HTML in Plait waits for an in-app web view, which the
[roadmap](ROADMAP.md#proposed-not-yet-agreed) lists as proposed. Sidelit's
own notes stay in Sidelit.

## Extensions

*Assumed:* each switch belongs to a project and is stored by the host, so it
follows the project to every device. Project settings list them in two groups:
**Craft** (Takes, Taste) and **Hardware and docs** (Boards, Guides, Numbers,
Demo ready). A feature that is off draws nothing and runs nothing.

An extension is mostly files and checks: document formats such as
`PRINCIPLES.md`, a guide's steps, and `DEMO.md`; the checks they define; and
lines in the skill. The core knows nothing about boards or demos.

## Build order

The milestones are worked in this order, and each is planned as a release.
The core is split across the first two releases so that the `plait` command,
waits, and checks ship before the rest:

1. **Core, first half (v0.2.0).** The `plait` command for today's operations;
   then waits, with approvals moved onto them and questions as the second
   kind (Claude Code's question first); runs, evidence, and checks.
2. **Core, second half, and the chore lane (v0.3.0).** Anchors; machine facts
   and devices; siblings, with the thread graph. Then the chore lane: its look
   is decided first, then issue-triggered runs, the review view, and writing
   results back to Linear.
3. **Checked work (v0.4.0).** Questions for each other harness, the extension
   switches, Guides, Numbers, Taste, and Point and say.
4. **Comparing tries (v0.5.0).** Takes, then Boards and Demo ready.

A release may also carry work outside these milestones. Version numbers are
planned, not promised: a release ships when its milestone is done.

Checks and evidence come before siblings, and Guides and Numbers before Takes,
because checking work is where agents need the most help and where Plait can
do what others do not (decided 2026-12-06; see [Direction](#direction-for-2027)).

Words and marks the features need (`take`, `Answer`, `Changed`, `Ready`,
`Not ready`, `device`, and a figure older than its facts shown in sand) are
proposed for Stillwater before any view uses them.

## Direction for 2027

Recorded on 2026-12-06. This is the reasoning behind the order above, not a
plan of its own; each part still needs its own design and agreement.

Models are becoming interchangeable, and the harness around them (tools,
permissions, memory, checks, and the loop that runs them) is where the
differences are. Agents can also produce far more than a person can check, so
checking is the limit on how much they help, and the work that matters most
is the hardest to check. Plait's aim is to be **the harness for work that has
to be right**: precise, undoable, and with evidence for what it claims,
including on real hardware.

- **Checks and evidence are the harness.** A turn record, a check's result,
  and a figure linked to the run that measured it are how a person trusts
  work without rereading all of it. They come first.
- **The person teaches the harness.** Plait learns from what the person
  decides, such as a repeated decline offered as a principle (Taste), not
  from changes it makes to itself unseen.
- **Choosing the engine.** Plait does not run models, but it can send each
  piece of work to the right one, for example chores to a local model and
  craft work to a frontier model. A harness that keeps a small model to its
  scope, budget, and checks is what makes it dependable. *To explore.*
- **Plait's harness for other clients.** Plait connects to agents through the
  [Agent Client Protocol](ACP.md). It could also offer its own harness the
  same way, so an editor or a CI job runs work with Plait's records, checks,
  and undo. *To explore.*
- **Harnesses for a field.** An extension is a harness fitted to one kind of
  work. Hardware and docs is the first.
- **Defaults match the claim.** A harness for work that has to be right does
  not start a new thread with no approvals. Today Codex threads start in
  `full_access` and Claude Code threads in `auto` (see [Host contract](HOST.md#codex));
  changing that needs agreement.

## Needs agreement

- Each primitive's host contract.
- The default mode for Codex and Claude Code threads.
- The chore lane's look: a review list or ordinary sidebar cards; how an issue
  enters the lane; how a person moves one out of it.
- Writing a chore run's result back to Linear. Today nothing writes to Linear
  without a person's explicit action (see [Linear](LINEAR.md)); this would be
  a narrow exception that a project turns on.
- The prompt tree's model, which siblings share with Attempts (see
  [Host-first Plait](HOST-FIRST.md#the-prompt-tree)).
- Whether extension switches are per project (assumed) or per person.
- The formats of a guide's steps, a linked figure, and `DEMO.md`.
- How a device is configured and what its command policy allows.
