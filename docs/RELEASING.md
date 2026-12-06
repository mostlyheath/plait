# Releasing Plait

Installed per-user apps and headless hosts update from GitHub Releases. A
merge to `main` releases nothing. A release is made when a person starts one:
GitHub builds `main` as it stands, signs the update manifest, and publishes
the selected preview or final release. Nobody tags by hand.

## How a change reaches a release

1. **Work on a branch.** `main` changes only through a pull request; GitHub
   refuses a direct push.
2. **Open a pull request.** GitHub runs the tests on it: the macOS check
   (format, lint, tests, and the real command sandbox, in a Rust half and a
   runtime half that run side by side) and the Linux check. For runtime or
   runtime-packaging changes, Linux also copies the runtime and dependencies
   into a temporary install layout. It runs the host read and restart tests
   and the thread agents tests against that copy using the same fixture rewrite as the installer test.
   A prose-only request skips the macOS check. The request can merge when both
   pass. It need not be up to date with `main`. A change that writes a
   person's files, or a file an older build reads, is also read by someone who
   did not write it before it merges.
3. **Merge.** The push to `main` runs the macOS check again, so changes that
   passed apart are tested together. If the merged commit has the exact tree
   the request's passing check tested, `main` reuses that result instead,
   and its run links the request's run. That holds only for a single merged
   request from this repository; anything else, or any doubt, runs the full
   check, including the installed layout tests on macOS.
   A failure there is fixed with another pull request before the next
   release. Even a prose-only push can replace a pending code check, so it checks
   the combined tree. Nothing is built for release and nothing is published.
4. **Release notes.** A pull request with a change people will notice adds a
   note to [`changes/`](../changes/README.md); the pull request's check
   validates it. There is no release-prep step: a release publishes the notes
   added since the previous release's tag, read from `main` as it stands. To
   preview them, run
   `python3 scripts/changelog.py notes <next tag> <previous tag>` with the tags
   `python3 scripts/release_plan.py main` prints. To change a note before the
   release, edit or delete it in a pull request. A preview with no new notes is
   refused before anything is built. Releases up to v0.1.0-preview.92 kept
   their notes in [CHANGELOG.md](../CHANGELOG.md), which is no longer updated.
5. **Release, when ready.** Run the **macOS build** workflow on `main` with
   **Build main and publish the next preview** checked, or:

   ```
   gh workflow run "macOS build" --ref main -f release=true
   ```

   The workflow refuses a release from any other branch. If `main` holds code
   that ships and has not been released, it builds it once: the package job,
   on the self-hosted Mac, builds, signs and notarizes the installers. The
   installer-test job then runs the installer smoke test against that signed
   build on a disposable GitHub runner, including migration to the prebuilt
   per-user install. It runs the full installed runtime suite with the real macOS command sandbox and installed
   desktop app, including verification of the desktop’s saved thread state.
   Its 25-minute deadline reports the active tests. The publish job writes
   `update.json`, signs it, and publishes the release with the app archive,
   host archive, packages, DMG, and checksums. The
   [native acceptance check](VERIFICATION.md#scenes-and-native-checks) drives
   the same package in a job of its own; it is advisory, and publishing does
   not wait for it. Check that the latest run on `main` passed before
   starting a release, whether it ran the tests or reused a pull request's
   result: the release run does not repeat those tests.

A preview run on a `main` that changed only docs, tests or CI since the last
preview publishes nothing; `scripts/release_plan.py` holds the list of paths
that never reach an installed app.

## Publishing v0.1.0

Check the notes with `python3 scripts/release_plan.py main --final` and
`python3 scripts/changelog.py notes v0.1.0 <previous tag>`. Once the latest
**macOS build** push check on that exact main commit succeeds, select **Build
main and publish the final Cargo version** or run

```sh
gh workflow run "macOS build" --ref main -f final=true
```

The final can promote the last preview with no new code or notes; its notes
then say it is that preview, as the release. Publication requires valid notes
and an unused final tag. The Linux check runs only on pull requests, so it gated
every change on that commit before it merged; the final needs no separate Linux gate. GitHub publishes a regular release with the same
signed update manifests. Preview users are offered the final on their next
update check. Bump the Cargo version before planning another preview.

## Preview numbers

Keep the Cargo version for `plait` and `plait-host` the same
(`MAJOR.MINOR.PATCH`). A preview is `v<version>-preview.N`. The workflow takes
the next `N` after the highest tag for that version, and creates the tag with
the release, on the commit it built, only when the build and the installer
test have passed. A build that fails uses up no number: fix it with another
pull request.

Installed apps see the release on their next launch or **Check for Updates…**.
The updater compares the signed version, so each release needs a newer tag.
Published tags and assets are not rewritten. A few earlier numbers have a tag
and no release, from when tags were pushed by hand; they stay as they are.

## Syncing the website's docs

After a release is published, update the docs on the website (the
`plait-site` repository) so they match that release. Sync them at the release
tag, not `main`: `sync-docs` reads each file with `git show <commit>:<path>`
from a plait checkout, so it publishes a committed revision, and each page
records the commit it came from. No workflow in this repository runs these
steps; a person does.

1. **Fetch the tag.** In the plait checkout the site reads (`../plait` beside
   `plait-site`, or the path in `PLAIT_DIR`), fetch tags so the release tag
   exists there.
2. **Check the page list.** `pages` in the site's `scripts/sync-docs.mjs` is a
   fixed list of files. The Guide is now several pages: `docs/GUIDE.md` is an
   index and the text is in `docs/guide/*.md`. When this was written, the list
   named `docs/GUIDE.md` but none of the files in `docs/guide/`. Before you
   sync a tag that has the split Guide, the list must name those pages, or the
   site will publish only the Guide's index. Change the list in `plait-site`
   first.
3. **Sync at the tag.** In `plait-site`, run `npm run sync-docs -- <tag>`,
   with the release's tag in place of `<tag>`. Without a tag it uses
   `origin/main`, which can differ from what was released.
4. **Commit** the synced files in `src/content/docs/`.
5. **Deploy and push.** Run `npm run deploy` (`cf deploy`; run `cf auth login`
   once first), then push the commit.

The sync prints the first 12 characters of the commit it used. Check that they
match the release's commit; each synced page's `commit` field holds the full
hash.

## Update signing key

Plait accepts only manifests signed by the key whose public half is
`PUBLIC_KEY` in `crates/plait-client/src/update.rs`. The private half is the
Actions secret **`PLAIT_UPDATE_SIGNING_KEY`**: 64 hex digits. The publish job
fails if the secret is missing or does not match the built-in public key.

The maintainer keeps a local copy outside Git with mode 0600. Back it up,
encrypted, off this computer: GitHub cannot return a secret's value, and losing
the key strands installed apps on their current version until they are
reinstalled with a build that trusts a new key. Do not generate a key per release
or sign test builds with it.

Create a key only when none exists, then store it as the secret:

```sh
cargo run -p plait-protocol --example update-key -- generate <private-key-file>
gh secret set PLAIT_UPDATE_SIGNING_KEY < <private-key-file>
```

`generate` refuses to overwrite a file and prints the public key to put in
`update.rs`. `update-key verify <dir>/update.json` checks a downloaded manifest
against the built-in key.

## What a signature covers

The manifest records the version, tag, revision, host build identity, and each
artifact's name, size, and SHA-256. Clients verify the signature before reading
any field, reject a tag that differs from the release they asked for, and
discard downloads whose size or digest differ. Workflow changes that can read
the signing secret can sign updates; review them like release code.

## Independent client and server releases

**Agreed contract; host operations in step 2 are built.** It implements the roadmap's
[independent release contract](ROADMAP.md#host-and-release-boundaries).
Today one signed `update.json` describes the app and its host together, and
the in-app update replaces both.

### What a release publishes

- Previews share one tag counter, `v<version>-preview.N`, followed by `v<version>` for the final. The `plait` and
  `plait-host` Cargo versions stay equal until 0.2.
- Two new signed manifests use the same release key, `schema_version: 2`:
  - `update-client.json` names `component: "client"`, the client archive,
    and the host protocol range the client speaks (`protocol.min`,
    `protocol.max`).
  - `update-host.json` names `component: "host"`, the host archive, its
    `build_id`, protocol range, capabilities, and a monotonic
    `storage_schema`. A host is never offered when its storage schema is
    older than the installed one.
- A release with only a host publishes `update-host.json` and the host
  archive. A release with only a client publishes `update-client.json` and
  the app. A release that carries both publishes both manifests.
- `update.json` (schema 1) is not changed. Its clients reject unknown fields
  and other schema versions, and it names a client and a host together. So
  until 0.2, every release that changes the client is published with its
  host and also publishes `update.json`; an older Plait can always update to
  one that reads the new manifests. Releases with only a host omit it, so an
  older Plait never offers them. Client-only releases begin at 0.2.
- A client archive keeps its bundled host for first-launch setup, which
  stays offline.

### How a client judges a server

- The client negotiates status from protocol 7 down to 1. A new
  versionless, read-only `host_info` reply gives the host's release, build,
  protocol range, capabilities, and storage schema. An older host refuses it,
  and the client falls back to the negotiated protocol and the existing
  feature probes.
- A server inside the client's range is compatible. A feature it lacks
  disables only that feature's controls, as today.
- A server newer than the client can speak asks the person to update Plait.
  One older than the client's minimum asks them to update the server. Neither
  sends, retries, or replays anything.
- The server update a client offers is the newest signed host whose
  protocol range overlaps its own, and never an older version or storage
  schema. When the newest host needs a newer client, Plait says so instead of
  offering it. Only the per-user LaunchAgent server is updated in the app;
  a manual or development host shows `plait-host update`.
- Protocols 1–6 stay supported until 0.2. Raising the minimum takes a
  release that announces it first.

### Update flows

- **Update Plait** replaces only the app and relaunches it. It never reads
  runs, unpacks a host, writes the service definition or `installed.json`,
  or prunes releases, so it works while threads run.
- **Update Server** follows these steps:
  1. It stages the verified host as an immutable release without marking it
     installed.
  2. It asks the host to drain (`drain_for_update`, capability `drain_v1`).
     New admissions are refused with `busy` ("Host is updating"), while
     accepted work finishes.
  3. While work is still running, the app shows how many runs remain, with
     **Cancel** (`cancel_drain`). When none remain, it switches over by itself.
  4. Activation restarts the service on the new release, waits until it
     answers, and confirms launchd runs it. Only then does it record the
     release as installed and prune the others. A failed start restores the
     previous definition and keeps both releases.

  A host without `drain_v1` falls back to today's double idle check.
- `plait-host update` uses the same stage, drain, and activate path, and
  adds `--stage`, `--wait`, and `--version`.
- First-launch setup stays bootstrap-only. It never replaces or downgrades
  an existing server.

### Order of work

1. Version 2 manifests, verification, and the release plan. These have
   Python and Rust tests for host-only, client-only, and combined releases,
   component mismatch, and mixed feeds.
2. **Built:** `host_info`, `drain_for_update`, and `cancel_drain` in the host. Runtime
   tests show that version 1–6 replies are unchanged, that drain blocks new
   admissions and queue drains while active work finishes, and that cancel
   restores admissions.
3. Compatibility checks and separate client and host update queries, tested
   against protocol 1–6 fixtures and out-of-range hosts.
4. Install primitives: a client-only update, host staging, and activation
   with rollback. macOS tests show a client update leaves the host
   untouched during an active run.
5. Separate update controls, drain progress, incompatibility notices, and
   the `plait-host update` options, each with scenes.
6. A cross-version check on CI, pairing the current client with the previous
   release's host and the reverse, and documentation.

## Packaging and signing

Building macOS distribution artifacts requires an Apple Silicon Mac with rustup,
Python 3, Node/npm, and full Xcode with Metal:

```sh
bash scripts/check.sh --require-command-sandbox
bash scripts/build-macos.sh
```

`scripts/build-macos.sh` builds the locked client and host binaries, generates Rust license
notices with pinned `cargo-about` 0.9.3, verifies the pinned Node **26.12.0**
download checksum, installs locked production npm dependencies without
lifecycle scripts, and validates Mach-O architecture, system-only dynamic links,
signatures, property lists, package contents, and archives. Building never
installs into `/Applications` or starts a LaunchAgent. Inspect a built app
locally with `open dist/Plait.app --args /absolute/path/to/repository`.

The **Third-party notices** button at the foot of Settings opens `Contents/Resources/THIRD_PARTY_NOTICES.txt` inside the
app. During packaging, `scripts/third_party_notices.py` combines the client
and host Cargo reports, the license from the verified Node archive, and
notices for the locked npm packages installed in the host payload. The host staging step removes
examples, test suites, and other development files before scanning the remaining files for known binary extensions,
magic bytes, and supported base64 and byte-array representations. Each match
requires a recorded package and version. Other JavaScript encodings can go undetected.
Each runtime binary record pins the file digest, including JavaScript containing base64
or byte-array modules. The report associates each copy with its component notices
and includes nested npm license and notice files. The collector preserves JavaScript
license banners, resolves recognized versioned banners to package notices, and uses
digest-pinned component lists for staged bundles. A new JavaScript file, changed bytes, or a changed
component list requires review against the package inventory. See the
[JavaScript notice sources](../packaging/js-notices/README.md). Photon dependency notices cite the
versioned sources used for both builds.
The Rust inventory follows normal dependencies for the target and excludes procedural
macros and their private dependencies. Both Linux host architectures generate their
Rust license texts with the same pinned cargo-about and template as the macOS build.
When cargo-about reports a canonical-text fallback for a shipped dependency, the
generator requires a checksum-verified notice from `packaging/rust-notices/`.
The app report also includes the bundled fonts, theme credits, and
harness icon licenses. The standalone macOS host carries its own report.

| Artifact | Purpose |
| --- | --- |
| `Plait-…-macos-arm64.dmg` | `Plait.app`, Applications shortcut, migration script, and instructions |
| `Plait-…-macos-arm64.zip` | App bundle with its bundled host archive and per-user install script |
| `Plait-Installer-…-macos-arm64.pkg` | Legacy system-wide installer (client and host) |
| `Plait-Client-…-macos-arm64.pkg` | Legacy system-wide client-only package (`/Applications/Plait.app`) |
| `Plait-Host-…-macos-arm64.pkg` | Legacy system-wide host-only package (`/Library/Application Support/Plait/Host`) |
| `Plait-Host-…-linux-{x86_64,arm64}.tar.gz` and `.sha256` | Linux host, bundled Node and runtime, and checksums |
| `update-host-linux-{x86_64,arm64}.json` and `.sig` | Signed Linux host update manifests |
| `Plait-Release-….json` and `.sha256` | Component metadata and artifact checksums |

**Signing status:** Releases are built on the maintainer's self-hosted Mac
(runner label `m2`), which holds the Developer ID Application and Installer
identities and the notary API key. The client, Rust host, bundled Node and
native modules are Developer ID signed with the hardened runtime, the packages
are signed with Developer ID Installer, and the app, packages and DMG are
notarized and stapled. `release.json` records `developer-id-notarized`.
Development and pull-request builds stay ad-hoc signed: signing is on only
when `PLAIT_CODESIGN_IDENTITY` is set ([signing script](../scripts/signing_macos.py)).
Update manifest signatures cover update verification; standalone artifact
checksums detect corruption.

Workflow runs upload `plait-macos-arm64-…` artifacts (14-day retention) before
the publish job creates the immutable GitHub release. Per-user installs place
immutable host releases under `~/Library/Application Support/Plait/Host/releases/<build-id>/`
(with `installed.json` and `~/Library/LaunchAgents/dev.plait.host.plist`);
legacy system-wide packages use `/Library/Application Support/Plait/Host/` and
`/Library/LaunchAgents/dev.plait.host.plist`. Threads, caches, and credentials
live outside program files.
