# Install and updates

Download the **DMG** from [GitHub Releases](https://github.com/mostlyheath/plait/releases), open it, and drag **Plait** into **Applications**. Open Plait from Applications; on first launch it sets up its local host automatically. You need Git and a model provider account. No Xcode, Rust, or separate Node installation is required; the host bundles pinned Node **26.12.0** and its runtime.

For a command-line install or update (run as your normal user, never under `sudo`):

```sh
curl --proto '=https' -fsSL \
  https://raw.githubusercontent.com/mostlyheath/plait/main/scripts/install.sh |
  bash
```

Use `--version <tag>` to pin a release or `--download <dir>` to verify and save the archive without installing. Initial script downloads verify SHA-256 checksums over HTTPS (detecting corruption, not publisher identity).

**Signing:**

- Plait releases are signed with a Developer ID and notarized by Apple, so they open without a Gatekeeper prompt, and the install script has Gatekeeper check what it downloads.
- Earlier previews were ad-hoc signed: the script installs one of those only with `--allow-unsigned`, and its first open needs **System Settings → Privacy & Security → Open Anyway**, once.
- Do not disable Gatekeeper.
- An earlier root-owned system-wide package install (`.pkg`) migrates once with the Terminal command above, which asks for administrator access once; threads, drafts, and credentials are preserved.

## In-app and headless updates

**Plait → Check for Updates…** (and the **Check for Updates** button at the foot of Settings) checks GitHub Releases for the newest signed manifest (`update.json`, verified with an embedded Ed25519 public key before trusting versions, sizes, or SHA-256 digests). Plait also checks quietly at launch and shows an **Update** button at the foot of the sidebar when a release is available.

**Install and Restart** replaces `/Applications/Plait.app`, installs the new host, restarts it, and reopens Plait with your tabs and drafts intact. Updates refuse to install while any thread is running or awaiting approval; finish or stop active runs first. Independent client and server updates are planned ([Releasing](../RELEASING.md#independent-client-and-server-releases)).

On a headless Mac host, run `plait-host update --check` and `plait-host update`. For Linux hosts, see [Remote hosts](../REMOTE.md#set-up-a-linux-host).

## Command-line client

Every host package includes the `plait` command (`plait --help`). On Mac, open the command palette (`Cmd-K`) and run **Install the plait command** to link `~/.local/bin/plait` to the installed host release; later host updates keep that link pointed at the active release. On Linux, the host installer and `plait-host update` link both `~/.local/bin/plait-host` and `~/.local/bin/plait` together.

## From a source checkout

Contributors can install a working tree as this Mac's per-user app and host:

```sh
scripts/update-installed-macos.sh
```

If runs are active, a changed host is staged rather than restarted; activate it later with `--activate-host` (or stage explicitly with `--stage-host`). See [Releasing](../RELEASING.md#packaging-and-signing) for building distributable packages.
