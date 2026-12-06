# Documentation

## Use Plait

- [Get started](guide/get-started.md): from download to your first commit.
- [Guide](GUIDE.md): install, machines, projects and threads, approvals, Git
  review, undo, Linear, automations, settings, and troubleshooting. One page
  per topic:
  - [Install and updates](guide/install.md): in-app and headless updates, and
    building from a source checkout.
  - [First launch and the local host](guide/first-launch.md): the client, the
    `plait-host` daemon, and what happens on first launch.
  - [Machines](guide/machines.md): the machines a window works on.
  - [Projects, threads, tabs, and drafts](guide/threads.md): tabs, the review
    panel, drafts, messaging, search, the queue, and images in messages.
  - [Models, providers, agents, and approvals](guide/models-and-approvals.md):
    providers and models, agents (Pi, Codex, Claude Code), and command safety.
  - [Changes, History, Files, and Worktrees](guide/changes-and-worktrees.md):
    Git review in the app, and worktrees.
  - [Turn records, review, and undo](guide/undo.md): host snapshots around every
    run, and undoing a run.
  - [Linear](guide/linear.md): signing in and browsing issues.
  - [Automations](guide/automations.md): a thread that the host runs on a
    schedule.
  - [Settings](guide/settings.md): the settings pages.
  - [Recovery and troubleshooting](guide/troubleshooting.md): what to do when
    something goes wrong.
- [Keyboard shortcuts](SHORTCUTS.md): the default bindings.
- [Remote hosts](REMOTE.md): run a host on Linux and reach it over SSH or
  Tailscale.
- [How Plait works](WALKTHROUGH.md): what happens to a message, from the
  app to the host and back.

## Develop Plait

- [Contributing](../CONTRIBUTING.md): build, checks, pull requests, and
  originality rules.
- [Architecture](ARCHITECTURE.md): the app, the host, and how state flows
  between them.
- [Host contract](HOST.md): the host's protocol, persistence, and safety rules.
- [Automations design](AUTOMATIONS.md): the design and host contract for
  automations. What a person sees is in the
  [Guide](guide/automations.md).
- [Design](../DESIGN.md): layout, interaction, tokens, and the order the design is built in.
- [Releasing](RELEASING.md): how `main` becomes a signed preview.
- [Verification](VERIFICATION.md): what the checks cover and what they do not.

## Plans

- [Roadmap](ROADMAP.md): what is next and why.
- [Host-first Plait](HOST-FIRST.md): the host owns all state; the app reads
  its stream.
- [Linear](LINEAR.md): the issue integration's contract.
- [Agent Client Protocol harnesses](ACP.md): the agreed contract for the next
  harness.
- [Thread graph](THREAD-GRAPH.md): the agreed design for splitting work
  into linked threads.
- [Documents](DOCUMENTS.md): reading, asking about, and editing documents
  natively.
- [Plait for iPhone and iPad](IOS.md): the planned Swift client and its
  first version.
- [The craft lane and the chore lane](CRAFT.md): host primitives, the
  features built on them, and the hardware and docs extension.
- [Linux sandbox](LINUX-SANDBOX.md): the open command-containment decision.
- [ADEMark plan](ADEMARK.md): what a published measurement would require.
