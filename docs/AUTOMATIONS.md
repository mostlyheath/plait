# Automations

What a person sees and what a run may do are in the Guide: [Automations](guide/automations.md). This page is the design and the host contract.

**Built and on for every host from v0.1.0-preview.87, except where marked planned.** A host older than that has no automations, and the desktop hides the section for it. The project owner agreed the product
decisions and the host contract below. Each pull request that changes storage
or the protocol still needs its independent review (see
[Contributing](../CONTRIBUTING.md)).
Tracked in [#13](https://github.com/mostlyheath/plait/issues/13).

For timer requests, see [Background requests (built)](HOST.md#background-requests-built).

## A receipt and its turn

The host records a receipt for each time an automation was due. A receipt
that says the run was accepted carries the request ID of the turn it
started, so the two can be matched without a change to the host contract:

- The message the run sent has the ID `request-` followed by the receipt's
  request ID.
- In a Git project the host keeps a record of each turn. The record lists the
  request IDs of its turn and says how it ended: finished, failed, stopped
  or interrupted.
- A thread in a plain folder keeps no turn records. Its receipts still match
  its messages, but nothing records how a run's turn ended, so **Runs** (in the
  [Guide](guide/automations.md#what-a-person-sees)) says only `Started`.

The runtime tests check both cases against a real host. The client holds the
newest turn records and messages of a thread, so an old run may show no
ending and may not open.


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
