# Plait for iPhone and iPad

**Status: planned.** Nothing on this page is built. The project owner decided
on 2026-12-05 that the iPhone and iPad app is written in Swift and is a client
of the same host protocol as the desktop. This page is the design for its
first version. The parts under [Needs agreement](#needs-agreement) are
decided before any app code merges, and the change to
[`AGENTS.md`](../AGENTS.md) named there lands with that agreement.

## Why

A host runs threads whether or not a laptop is open. Today the only way to
follow one, answer its approval, or send the next message is the Mac app. The
iPhone and iPad app lets a person do that from wherever they are: read where a
run is, answer what it is waiting for, and start the next step.

It is a client, not a second Plait. The host keeps every thread, run, record,
and setting, as it does for the desktop (see [Host-first Plait](HOST-FIRST.md)).
The app holds only its connection details, its own tabs and selection, and
request IDs it has not yet seen answered.

## The first version

A person can:

- add a machine by its tailnet name and see whether it can be reached;
- see that machine's projects and threads, with each thread's state;
- open a thread and read its conversation live, including tool calls and their
  results, as the host reports them;
- write and send a message, or queue one while a run is working;
- answer an approval: allow or deny the exact call it shows;
- stop a run;
- start a thread in a project, with the project's default harness and model.

Each of these is an operation the host already offers
([Host contract](HOST.md)). The first version adds no host operation.

Not in the first version: Git review and writes, turn records and undo,
settings for harnesses, providers, keys, and command policy, Linear,
automations, the thread graph, the agents view, documents, and images in a
message. Each comes later, when the desktop's version of it is settled.

## Connecting

The app connects to a host over Tailscale, with the host's tailnet listener
(see [Connect over Tailscale](REMOTE.md#connect-over-tailscale)):

1. On the host: `plait-host tailnet allow --me`, then
   `plait-host install-service --tailnet`.
2. On the iPhone or iPad: the Tailscale app, signed in to the same tailnet.
3. In Plait: **Add machine**, with the machine's tailnet name and port
   (7419 unless changed).

The listener asks Tailscale who each peer is before it reads a byte and admits
only logins the owner allowed, so a phone signed in as the owner is admitted
and nothing else is. The app stores no password or key. SSH is not offered:
it would need a key on the phone, and the tailnet listener already
authenticates the device.

The listener exists only on Linux hosts today. A Mac host is reached from the
app once it has a listener of its own; until then the app shows that machine
as not reachable and says why.

### The link

The app speaks the remote link the desktop uses: framed streams over one TCP
connection. A frame is a 4-byte big-endian stream number, a 1-byte kind
(open, frame, close, error, ping), a 4-byte big-endian length, and the
payload. An open carries one request of at most 64 KiB; a frame carries one
reply or event of at most 1 MiB. A link has at most 32 streams. The Swift
code follows the definition in `crates/plait-protocol/src/frame.rs`. Encoded
frames and recorded host replies are checked in as fixtures that both the Rust
and the Swift tests read, so the two cannot drift without a failing test.

### Leaving and coming back

iOS suspends an app's sockets soon after it leaves the screen. The app does
not try to keep them open:

- When it comes back, it reconnects and asks for the latest snapshots. It
  replaces what it shows and never appends to it, as the desktop does.
- A message whose reply was lost keeps its request ID in the app's storage,
  including across a relaunch. Sending again reuses that ID, so the host
  returns the original receipt instead of starting a second run.
- An approval answered while the link dropped is checked against the
  snapshot after reconnecting. An approval that was already used returns
  `not_found`, and the app shows the thread's current state.

The first version sends no notifications. Telling a phone that an approval is
waiting, while the app is closed, needs a push service between the host and
Apple, which is a separate decision (see [Needs agreement](#needs-agreement)).

## Layout

**iPad**, wide: the sidebar of projects and threads on the left and the
thread on the right, as on the Mac. In Split View or Slide Over it becomes the
iPhone layout. A hardware keyboard gets the desktop's
[shortcuts](SHORTCUTS.md) where they mean the same thing, such as Enter to
send and Escape twice to stop.

**iPhone**: a stack. Machines, then a project's threads, then a thread. The
message box sits above the keyboard. An approval takes the message box's
place until it is answered, so the one thing the run is waiting for is the
one control on the screen.

The app follows [Stillwater for apps](https://github.com/mostlyheath/stillwater/blob/main/APPS.md)
in Stillwater Deep and Stillwater Light, following the system appearance:
the same color roles, marks, words, and rules as the desktop. A state is a dot
and a word. One running mark per region. Nothing shifts when a state appears.
One primary action per view.

Touch needs three things Stillwater does not yet say. They are proposed there
first, and the app uses them only once they are agreed:

- a touch target of at least 44 points, even where the drawn control is
  smaller;
- type sizes that follow the system's text size setting, starting from the
  four chrome sizes and the reading size;
- what replaces hover: a long press shows what hover would show.

## Code

- **Language.** Swift and SwiftUI, with no Rust in the app. The desktop
  stays Rust and GPUI.
- **Place.** `apple/` in this repository: a Swift package, `PlaitKit`, that
  holds the link, the request and reply types, and the client state; and the
  app target, which holds only views. `PlaitKit` has no UIKit or SwiftUI
  dependency, so its tests run without a simulator.
- **State.** As in the desktop, state owns transitions and views own
  presentation. Networking and JSON decoding never run on the main actor.
- **Dependencies.** None beyond Apple's SDK in the first version. Any later
  dependency is pinned and its license kept, as for the rest of Plait.
- **Protocol.** The app sends the highest protocol version both sides
  support, read from `host_info`, and treats an operation the host lacks as
  an older host, as the desktop does.

## Speed

These are gates in CI once the app builds there, not targets:

- Cold launch to the last machine's thread list: 1 second on a recent iPhone,
  with the host reachable.
- Opening a thread to its first frame: 150 ms after its snapshot arrives.
- A snapshot event to the screen: one frame.
- Scrolling a long conversation: no dropped frames on a 120 Hz screen.

## Building and releasing

- Builds need Xcode on a Mac. CI builds and tests the app on the self-hosted
  Mac runner; a Linux machine can edit the code but cannot build the app.
- Releases go to TestFlight, signed with the account that signs the Mac app.
  A TestFlight build is published only when a person starts a release, as for
  the Mac (see [Releasing](RELEASING.md)).
- The App Store is a later decision.

## Build order

1. `PlaitKit`: the link, `host_info`, `list_threads`, and `watch`, with tests
   against the shared frame fixtures and a recorded host session.
2. The iPhone stack: machines, threads, a thread read live.
3. Sending, queueing, stopping, and request-ID recovery.
4. Approvals in the message box's place.
5. The iPad split layout and keyboard shortcuts.
6. Starting a thread.
7. TestFlight from CI.

## Needs agreement

- The change to `AGENTS.md`. Proposed wording for its second line: "The
  desktop is Rust + GPUI. The iPhone and iPad app is Swift + SwiftUI, under
  `apple/`, with no Rust. TypeScript is for the runtime sidecar and probes."
- `apple/` as the app's place in this repository, rather than its own
  repository.
- The three touch rules, in Stillwater first.
- Notifications: whether a host sends them through a push service, which
  service, and what a notification may say. A notification leaves the tailnet,
  so it must not carry a message, a path, or a tool call.
- A tailnet listener on Mac hosts.
