# Saved state from v0.1.0-preview.83

The desktop JSON files and the contents of `host.tar.gz` were written by
Plait at commit `96c5ad25504b5dd57461eb6e7521b251a8515bd3`
(`v0.1.0-preview.83`). The generators supply synthetic messages, settings,
IDs and one file edit. Every persisted file was produced by the tagged code.

The desktop example uses the preferences writer, session journal, Linear
draft writer and tab encoder. The local and remote machines have different
text under the same draft ID. The local draft also differs from the legacy
journal copy. The fixture includes a queued send, a Linear edit with its
original issue version and retry ID, and two ordered tabs with a file bookmark.
The logical host store is `/fixture/store`. The desktop test supplies that
identity and a catalog for the saved checkout when opening a private copy.

The archive holds the closed `host.sqlite`, the separate Claude transcript,
and the Git objects, index and refs for a completed turn that added a line
to `notes.txt`. The generator uses the tagged runtime's store, external
transcript writer, device state operation, record indexer, and the tagged
Rust host's record helper. The history includes a message beyond the saved
snapshot. A follow-up and a checkout waiter keep their order and move to
held on restart. The host's copy of the tabs comes from the desktop writer.
The tests set the clock to the fixture date so ordinary record expiry does
not turn an upgrade into a retention test.

Preview.83 kept unsent composer drafts on the desktop and had no automation
scheduler. The current runtime creates an automation after upgrade using a
scripted placement response, then reopens its definition after rollback.
The tests exercise persistence and recovery without starting an agent.

## Run with the released readers

From the repository root, with the current runtime dependencies installed:

```sh
scratch=$(mktemp -d)
export PLAIT_PREVIEW_83="$scratch/preview-83"
bash tests/fixtures/preview-83/prepare.sh "$PLAIT_PREVIEW_83"
cargo test -p plait-client --test preview_83
(cd runtime && node --test test/preview-83.test.ts)
```

Linux PR CI prepares those readers before running its ordinary Cargo and npm
suites. Each test opens and edits its own copy with the current build and
reopens it. With the pinned readers present, preview.83 opens those same
files and the current runtime reads a queued input written during rollback.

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
checkout afterward. Keep the generated archive and the regular files in the
fresh desktop tree except `session/desktop.lock`. A new machine ID changes
the remote machine filename on regeneration. Git records and SQLite files
also carry timestamps and filesystem identities.
