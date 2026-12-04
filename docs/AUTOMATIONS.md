# Automations

**Built and on for every host from v0.1.0-preview.87, except where marked planned.** A host older than that has no automations, and the desktop hides the section for it. The project owner agreed the product
decisions and the host contract below. Each pull request that changes storage
or the protocol still needs its independent review (see
[Contributing](../CONTRIBUTING.md)).
Tracked in [#13](https://github.com/mostlyheath/plait/issues/13).

An automation is a thread that runs on a schedule. You give it instructions
once, say where it works and when, and the host runs it while you are away.
Results arrive the way any thread's do: an unread mark and an alert.

For timer requests, see [Background requests (built)](HOST.md#background-requests-built).

## What a person sees

The sidebar has a second section, **Automations**, below **Projects**, once
there is an automation to list. Each
automation is one thread, and its card is drawn like a thread's:

- The mark and the word on the first line are the thread's: working, `Approve`,
  `Failed`, `Interrupted`, or `Done` for a finished run you have not read. A
  thread with nothing new has a hollow mark and no word. While the host sets
  an automation up the word is `Preparing`; if set-up failed it is `Failed`,
  with the reason under the name.
- The second line is the schedule in words and the next run. A paused
  automation says `Paused` there, and why on the line below.
- The third line is the latest run as the host recorded it: `Started 6m ago`,
  `Skipped:` and the reason, or `Missed`. `Started` means the host accepted
  the run; how its turn ended is in the thread.
- Hover text adds the folder it works in and the time zone.

The **⋯** button on a card, or a right-click, opens **Run now**, **Pause** or
**Resume**, **Edit…** and **Delete…** without opening the thread. A card
whose set-up failed offers **Edit and try again…**, which opens a new form
with the same settings and removes the failed one once the new one is
created, and **Delete…**.

An automation has:

- **Instructions:** the message sent at each run.
- **When:** once at a time, hourly, daily at a time, on weekdays at a time, or
  weekly on chosen days. The time zone is shown and defaults to this Mac's.
  Before you save, the form shows the schedule in words and its next three
  run times in that time zone, worked out by the host's rules, daylight
  saving included. A one-time schedule whose time has passed says it would
  not run.
- **Where it works:** a project, or any directory on that machine.
- **Harness, model and mode:** chosen like a new thread's.
- **Catch-up window:** how late a missed run may still start. The default
  follows the schedule: 30 minutes for hourly, 12 hours for daily, weekday
  and weekly schedules, and 12 hours for a one-time run. In the form it is
  under **Options**, as **If a run is missed**: start if under the default
  late, **Skip it**, or **Custom…** with a window such as `45m` or `2h`.
  **Skip it** is a window of one minute: a run starts on time or is recorded
  as missed. A window of `0` misses every scheduled run, because the host
  starts a run only when it is no later than its window; the form warns
  before saving one.
- **A name.** The form suggests one from the first sentence of the
  instructions until you type your own.

The form asks for the instructions, when, where and the agent in that order.
Its header names the machine the automation will live on, and under When it
says the schedule in words with its time zone.

The time, the date of a one-time run and the time zone are chosen from
lists you can search: every half hour, the next 90 days, and this Mac's time
zones. Each list also takes a typed value, such as `07:45`, `2027-03-01` or
a zone's full name. Times are on a 24-hour clock. Starting an automation
from a branch or worktree of the project is planned
([design](../DESIGN.md#new-automation--partly-built-step-33)).

Its controls are **Run now**, **Pause** and **Resume**, **Edit**, and
**Delete**, on the card's menu; **Run now** and **Pause** are also at the top
of its thread, and **Edit** and **Delete** are in the command palette. A new automation
starts paused until you press **Create**.

**Runs**, at the top of an automation's thread, lists what the host recorded
for each time it was due, newest first: when, in the automation's time zone,
and `Started`, `Skipped`, `Missed`, `Paused` or `Failed` with the host's
reason. It is closed until you open it, and shows how many runs were skipped
or missed beside its count. A run that started in a Git project also says how
its turn ended, and clicking a run whose message is in the conversation
scrolls to it. The newest 50 are listed and the rest are counted.

### Each run is a turn

Every scheduled run is a new turn in the automation's one thread, so the agent
sees what it did last time and you read the results top to bottom. A run's
message is marked as scheduled, with the time it was due. You can also type
in the thread between runs to steer or ask about a result. Those turns are
ordinary turns with the thread's usual approvals or permissions. Long threads rely on
each harness's own context compaction; Plait does not reset the conversation.

### A receipt and its turn

The host records a receipt for each time an automation was due. A receipt
that says the run was accepted carries the request ID of the turn it
started, so the two can be matched without a change to the host contract:

- The message the run sent has the ID `request-` followed by the receipt's
  request ID.
- In a Git project the host keeps a record of each turn. The record lists the
  request IDs of its turn and says how it ended: finished, failed, stopped
  or interrupted.
- A thread in a plain folder keeps no turn records. Its receipts still match
  its messages, but nothing records how a run's turn ended, so **Runs** says
  only `Started`.

The runtime tests check both cases against a real host. The client holds the
newest turn records and messages of a thread, so an old run may show no
ending and may not open.

### Where it works

- **A Git project:** the automation gets its own worktree, created from the
  project's current commit when you create the automation, and every later run continues
  there. Your checkout is never touched. Its changes stay in that worktree
  until you review them in Changes or the Worktrees tab. An automation never
  commits or pushes.
- **A plain folder:** runs work in place. If you choose a folder inside a broader Git checkout, creation asks you to choose the project instead. If the host reports the directory is busy, the occurrence is skipped.

### Making one

- **New automation…** in the Automations section of the sidebar opens the form
  on the current machine.
- **Make automation from this thread** (the thread's ⋯ menu or the command
  palette) opens it prefilled with the thread's project, harness, model, mode,
  approval and last message. This is the way to make one from a Codex or Claude
  Code thread: Plait adds no tools to those harnesses (see the
  [roadmap](ROADMAP.md#harnesses-and-tools)).

The form asks for a name, the instructions, where it works and when it runs.
**Its own worktree** gives the automation one worktree of the project you
choose, which every run continues in; **In place** runs in a plain folder
and changes it directly. The
schedule uses the kinds listed above; **Once** defaults to today's date in the
chosen time zone. The form reads the command policy for that place before it
creates anything, and refuses if it cannot, rather than guessing a broader one.

**Create and run once now** creates the automation, starts one run as soon
as it is set up, and opens its thread, so you can see what a run does
before the schedule first fires. The run is the same as **Run now**. Plait
waits up to two minutes for set-up while the window stays connected; if
set-up fails or the app quits first, no run is started and the schedule is
unchanged.

Nothing is scheduled until the host confirms **Create**. Each open form has one
creation request, so pressing Create again after a lost reply never makes a
second automation. If Plait couldn't confirm an attempt, the form says so and
offers **Retry**, which resends exactly what was sent. Changing the form after
that asks first whether to retry the earlier attempt or discard it; discarding
checks the host and warns when a duplicate is possible. Closing the form keeps
the attempt: the next time the form opens on that machine, it offers it again.

**Edit** on the automation's card opens the same form filled with what the
host saved. Name, instructions, schedule, model, mode or approvals, and
catch-up window can change. Where it works and its harness cannot, because the
automation's thread is bound to both; to change them, make a new automation.
**Save** replaces the definition, and the schedule continues from that moment.
Saving the same thing twice changes nothing else, so a lost reply needs no retry choice; each save restarts the schedule from that moment, so a run that was due and not yet started is skipped.

In a Pi thread, asking for something to happen on a schedule ("do this every
weekday at 9") lets the agent draft an automation with its `draft_automation`
tool. The draft shows in the thread with its name and schedule, and
**Review and create…** opens the form filled with the draft's name,
instructions, schedule and catch-up window, and the thread's project, harness
and model. Nothing is scheduled until you press **Create**. The tool is never
offered in an automation's own thread, so a
scheduled run cannot draft another automation. Runs in a detached runner (`PLAIT_DETACHED_RUNNERS`) are not offered it yet. A draft whose arguments are too
long for the host to keep whole shows as text, without the button.

### When it needs you

A run in progress pauses whenever it reaches something it may not do alone.
That includes an approval under **Ask each time**, a call a Sandboxed command policy does not allow
without approval, or a Codex or Claude Code permission request. The usual
approval card appears in the automation's thread, and the thread shows in
**Needs you** with an alert. Nothing is lost.

While a run waits, or is still working, a scheduled run that falls due is
skipped. The card's third line records the skip and the host's reason. Runs
never overlap.

Finished runs mark the thread unread and raise the usual thread alert. Failed
and interrupted runs show in **Needs you**.

### Missed runs

The host runs automations; the desktop does not need to be open. A run cannot
start while the host is down or the Mac is asleep. When the host comes back:

- If the latest missed run is still inside the catch-up window, it starts
  once.
- An unsubmitted scheduled claim can start only if it is still the latest occurrence and within its saved catch-up window.
- Every other missed run is recorded as missed. Missed runs never pile up into
  a burst.

After a wake, the host waits a short settling time (about a minute, for the
network and disks to return) before it starts a run. That wait counts against
the catch-up window.

### When its project or directory is gone

If the project or directory an automation works in has been moved or deleted,
or its worktree is missing, the automation pauses. Its card says why, and the
next run is not attempted until you fix the location and press **Resume**.

## What a run may do

Saving an automation is your consent to its scheduled runs exactly as shown:
its instructions, where it works, its harness, model, mode or approvals, and its
schedule. Changing any of these is a new save, so you see the new version
before it runs.

- **Pi** runs use the **Approvals** chosen in the form (**Automatic** unless you change it) and the project's own command policy. If
  the project is Sandboxed, the sandbox applies. Pi's file tools still refuse to
  change files that were already dirty.
- **Codex and Claude Code** runs use the mode the automation names, under
  their own rules. The form says plainly that Plait's approvals and command policy
  do not cover them.
- Scheduled runs never commit, push, create other worktrees, change
  credentials or settings, or loosen a project's command policy.
- A scheduled run cannot create or change automations. Only a turn you send in
  an ordinary Pi thread can draft one, and only **Create** schedules it.
- The consent covers scheduled runs and **Run now** only. Turns you type in the
  thread use the thread's usual approvals or permissions.
- **Pause** and **Delete** stop future runs. A run already in progress keeps
  going; stop it with the thread's Stop control.

## Host contract

The host owns automations. The desktop is a client of them, like threads.

- **Storage:** `STORE/automations-v2.sqlite` holds definitions, their thread IDs,
  schedule start times, occurrence claims, click IDs and receipts. The ordinary host store owns
  the thread and its turn history.
- **Earlier stores and rollback:** builds before this one used
  `STORE/automations.sqlite`. On its first start this build imports the
  definitions, pending placements and receipts from it, then renames it to
  `automations.sqlite.imported`. Each schedule resumes after its latest receipt.
  If the host rolls back to an older build, that build finds no automations, so
  nothing runs until the newer build is back. Automations made while rolled back
  stay in the older build's file and are not imported. An earlier store that
  cannot be read is left where it is, and the host starts with no automations.
  One that is locked is tried again at the next start.
- **Creation:** `create_automation` takes a creation request ID and a definition.
  It persists the definition and returns `state: "preparing"` and
  `admission_request_id` immediately. The service requests worktree placement
  for Git projects, including Git roots selected as directories, and in-place placement for plain folders. Plain folders use an idempotent thread creation request that checks the folder again before saving the thread. A pending folder check leaves no in-place admission plan for an older host to recover. For worktrees, the service checks
  `admission_status` in the background, with one outstanding request per
  placement. With automations enabled, the background socket operation
  `advance_automation_placement` takes the automation ID and starts or polls that saved placement.
  Its reply does not wait for checkout checks or admission. Poll `automation_status` by automation ID, or refresh the list.
  Pending placements survive host restart. Failed placement exposes the
  reason through status and does not enable the schedule.
- **Runs:** the timer checks the thread settings and command policy against
  the saved definition. A mismatch pauses the schedule. An active thread or
  busy checkout skips the occurrence. Otherwise the host accepts the message
  through the desktop's durable Wait operation, `submit_checkout`. The
  host checks the pending claim, current automation revision and saved approval
  immediately before enqueueing. The occurrence receipt says `queued` when the host accepts it. If another run
  takes the checkout during admission, the message waits with its saved
  approval and command policy. Desktop requests continue during that wait.
  A missing or replaced checkout pauses the schedule.
- **Run now:** the host saves the click ID and its claim in one transaction
  before anything is submitted. Repeating a click ID returns its original claim,
  or its receipt once there is one.
  - If a scheduled occurrence is due within its catch-up window and has no
    receipt yet, the click joins it and uses its scheduled request ID. A click
    received just before the hour and handled after it joins that hour, so it
    runs once.
  - Otherwise the click gets its own claim, even right after a scheduled run
    was recorded. If that run is still working, the click's run is skipped
    because the checkout is busy.
  - A click received before an edit that the host handles after it returns a
    conflict.
  - One run starts at a time for each automation. A second claim that becomes
    ready while one is starting is recorded as skipped.

  Run now returns the claim ID as `occurrence.request_id` with outcome
  `pending` while work is outstanding. Read the final receipt with
  `get_automation`, or repeat the same click ID.
- **Request ordering:** with automations enabled, desktop requests and individual
  background host requests take turns on the host’s sidecar mutex. A desktop edit can run
  between the scheduler's checkout check and submission. Placement, polling
  and run completion happen in background steps.
- **Operations:** `list_automations` returns each automation's ID, name,
  schedule, target path, state, next run and last result. Use `get_automation`
  with an ID to read the full instructions and occurrence receipts.
  `update_automation` takes the ID
  and a full definition. `pause_automation`, `resume_automation` and
  `delete_automation` take the ID. `run_automation_now` also requires a
  request ID. A create request from a thread supplies `caller.thread_id`;
  the host refuses creation from an automation's own thread. Pause and delete
  stop scheduling. Deletion keeps the ordinary thread and its history. To
  stop a turn already in progress, use the thread's Stop control. The current
  host Stop request addresses the thread as a whole.
- **No replay:** an interrupted run is shown as interrupted and is never
  rerun. The next occurrence runs on schedule.
- **Timer:** one host timer is armed for the earliest next occurrence. It is
  computed again after a wake, a clock change, or an edit. Startup and wake
  both allow one minute for settling.
- **Planned desktop protocol:** a new `automations` capability and its operations. An older
  client does not see the Automations list. If it opens an automation's
  thread, it must not present scheduled turns as approved one call at a time.
  How it shows them is part of the compatibility review.
- **Machines:** an automation belongs to the host it was created on. The
  sidebar shows the selected machine's automations.

## Not in the first version

Cron or RRULE expressions; script jobs and shell prechecks; event triggers
(for example a new Linear issue); scheduling one automation across machines;
alerts beyond the existing thread alerts. Linux command containment and remote
execution keep their existing gates.

## Build order

1. Host: storage, occurrence identity, timer, and admission behind a setting,
   with tests and no UI.
2. Protocol, the Automations list, the automation thread, and the form.
3. The Pi draft-an-automation tool and **Make automation from this thread**.
4. Inspection in the native macOS app before calling it done.

## Acceptance checks

- Schedules: time zones and daylight-saving boundaries, clock changes, sleep
  and wake, missed runs inside and outside the catch-up window.
- No duplicates: lost replies, **Run now** at the same time as a scheduled
  run, crashes before and after admission.
- Sharing: a busy directory, concurrent typed turns, a waiting approval
  skipping the next run, Stop and cleanup.
- Edits racing runs: pause, edit, delete during a run; an unavailable model;
  a moved or deleted project pauses with its reason.
- A scheduled run that tries to draft an automation is refused.
- Settling after wake, and its wait counted against the catch-up window.
- Consent: a run never uses an older revision, and typed turns do not
  inherit the scheduled-run consent.
- With the desktop closed, a Pi edit-and-command run completes under a
  scripted provider. The desktop reconnects to the same history.

## Decided

- **One worktree per automation,** not one per run. Each run continues the
  automation's own work, and there is one branch to review.
- **Automations is a second sidebar section** below Projects, not a switch.
