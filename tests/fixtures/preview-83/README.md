# Saved state from v0.1.0-preview.83

The desktop JSON files and the contents of `host.tar.gz` were written by
Plait at commit `96c5ad25504b5dd57461eb6e7521b251a8515bd3`
(`v0.1.0-preview.83`). The generators supply synthetic messages, settings,
IDs and one file edit. Every persisted file was produced by the tagged code.

The desktop example uses the preferences writer, session journal, Linear
draft writer and tab encoder. The local and remote machines have different
text under the same draft ID. The local draft also differs from the legacy
journal copy. The fixture includes a queued send, a new-thread draft filled
from a Linear issue, a new Linear issue form, an edit with its original version and retry ID,
and two ordered tabs with a file bookmark. The remote machine connects to
`build.example` on port 4242. The logical host store is `/fixture/store`.
The desktop test supplies that identity and a catalog for the saved checkout
when opening a private copy.

The archive holds the closed `host.sqlite`, the separate Claude transcript,
and the Git objects, index and refs for a completed turn that added a line
to `notes.txt`. The generator uses the tagged runtime's store, external
transcript writer, device state operation, record indexer, and the tagged
Rust host's record helper. The store includes a Pi thread, a read-only Codex
thread, and a Claude thread whose transcript retains its external session ID.
The Claude history includes a user message beyond the saved snapshot. A follow-up
and a checkout waiter keep their order and move to held on restart. The
host's copy of the tabs comes from the desktop writer.
The tests set the clock to the fixture date so ordinary record expiry does
not turn an upgrade into a retention test.

Preview.83 kept unsent composer drafts on the desktop and had no automation
scheduler. On upgrade, the test scripts placement for an automation, persists
its thread in the host store, and records a completed agent from scripted Claude
events. It pins the original thread and saves a fingerprint supplied by a
scripted checkout observation. Preview.83 reads the project and threads, starts
a follow-up on the automation thread, and queues input on the original thread.
The current build checks the automation, agent, pin, fingerprint and request
markers again. Both writers set `consumed` explicitly. A separate savepoint
exercises the insert and update triggers for writers that omit the marker.

## Run with the released readers

From the repository root, with the current runtime dependencies installed:

```sh
scratch=$(mktemp -d)  # Choose a volume with room for a separate Cargo build.
export PLAIT_PREVIEW_83="$scratch/preview-83"
bash tests/fixtures/preview-83/prepare.sh "$PLAIT_PREVIEW_83"
cargo test -p plait-client --test preview_83
(cd runtime && node --test test/preview-83.test.ts)
```

Linux headless CI prepares the readers on pull requests, pushes to `main`,
and manual runs. Each test upgrades a private fixture copy. Before rollback,
the desktop saves a machine tint, all five Show switches, the All machines
sidebar choice, a Graph tab, and pending automation creation and Run now IDs.
Preview.83 rewrites preferences, both machines' drafts, the journal, Linear
forms and tabs. The current build checks those edits and recovers the same
automation request IDs. Preview.83 rewrites only the preferences and tab
kinds it understands, so its resave drops the tint, Show switches, All
machines choice and Graph tab.

## Regenerate the data

The fixture was generated on Linux. After the preparation above, run:

```sh
fixture="$PWD/tests/fixtures/preview-83"
"$PLAIT_PREVIEW_83/desktop-reader" generate "$scratch/desktop"
(cd "$PLAIT_PREVIEW_83" && cargo build --locked --target-dir "$PLAIT_PREVIEW_83/target" -p plait-host)
cp "$fixture/generate-host.mjs" "$PLAIT_PREVIEW_83/runtime/"
PLAIT_HOST_EXE="$PLAIT_PREVIEW_83/target/debug/plait-host" node "$PLAIT_PREVIEW_83/runtime/generate-host.mjs" "$scratch/host" "$scratch/desktop/tabs.json"
(cd "$scratch/host" && tar --owner=0 --group=0 --numeric-owner -czf "$scratch/host.tar.gz" host.sqlite review.claude.sqlite records)
```

The host generator creates a disposable checkout at
`/tmp/plait-preview83-project`, refuses an existing path, and removes its
checkout afterward. Replace `host.tar.gz` and the desktop files with the generated
archive and regular files in the fresh desktop tree, excluding
`session/desktop.lock`. A new machine ID changes the remote machine filename
on regeneration. Git records and SQLite files also carry timestamps and
filesystem identities.
