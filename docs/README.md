# Documentation

## Use Plait

- [Guide](GUIDE.md): install, machines, projects and threads, approvals, Git
  review, undo, Linear, automations, settings, and troubleshooting.
- [Keyboard shortcuts](SHORTCUTS.md): the default bindings.
- [Remote hosts](REMOTE.md): run a host on Linux and reach it over SSH or
  Tailscale.
- [Automations](AUTOMATIONS.md): threads the host runs on a schedule, and
  their host contract.
- [How Plait works](WALKTHROUGH.md): what happens to a message, from the
  app to the host and back.

## Develop Plait

- [Contributing](../CONTRIBUTING.md): build, checks, pull requests, and
  originality rules.
- [Architecture](ARCHITECTURE.md): the app, the host, and how state flows
  between them.
- [Host contract](HOST.md): the host's protocol, persistence, and safety rules.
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
- [Linux sandbox](LINUX-SANDBOX.md): the open command-containment decision.
- [ADEMark plan](ADEMARK.md): what a published measurement would require.
