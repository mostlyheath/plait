//! Per-user installation: immutable host releases, the LaunchAgent that runs
//! the active host, and replacement of the running app bundle.
//!
//! Everything lives in locations the user owns, so updates need no
//! administrator access. Earlier previews installed root-owned files with
//! Installer packages; those need a one-time migration first.

use super::{Error, Offer, invalid, valid_build_id};
use std::{
    fs, io,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
    process::{self, Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const LABEL: &str = "dev.plait.host";
const LEGACY_AGENT: &str = "/Library/LaunchAgents/dev.plait.host.plist";
const LEGACY_HOST: &str = "/Library/Application Support/Plait/Host";
const MIGRATE: &str = "This Plait was installed system-wide by an Installer package. \
    Run the Terminal install command from the Plait README once to move it to a per-user install; \
    it asks for your administrator password once, and later updates install from here.";
const MIGRATE_CLI: &str = "This Plait was installed system-wide by an Installer package and must \
    be migrated to a per-user install first. Run the Terminal install command from the Plait README \
    once, then run this command again.";

/// Where one user's host releases, service definition, and store live.
pub struct Layout {
    pub host_base: PathBuf,
    pub agent: PathBuf,
    pub store: PathBuf,
    pub cache: PathBuf,
    pub cli_link: PathBuf,
}

impl Layout {
    pub fn for_user(home: &Path) -> Self {
        Self {
            host_base: home.join("Library/Application Support/Plait/Host"),
            agent: home.join("Library/LaunchAgents/dev.plait.host.plist"),
            store: home.join(".local/share/plait"),
            cache: home.join("Library/Caches/dev.plait.desktop/updates"),
            cli_link: home.join(".local/bin/plait"),
        }
    }

    pub fn releases_dir(&self) -> PathBuf {
        self.host_base.join("releases")
    }

    pub fn executable(&self, build_id: &str) -> PathBuf {
        self.releases_dir().join(build_id).join("bin/plait-host")
    }

    pub fn cli_executable(&self, build_id: &str) -> PathBuf {
        self.releases_dir().join(build_id).join("bin/plait")
    }
}

pub fn legacy_install() -> bool {
    Path::new(LEGACY_AGENT).exists() || Path::new(LEGACY_HOST).exists()
}

fn run(command: &mut Command) -> Result<String, Error> {
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Unsupported(format!(
            "{:?} failed: {}",
            command.get_program(),
            detail.trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn unique(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(".{prefix}-{}-{nanos}-{seq}", process::id())
}

pub const CLI_LINKED_MESSAGE: &str =
    "Linked ~/.local/bin/plait. If `plait` is not found, add ~/.local/bin to your PATH.";

/// What currently exists at `~/.local/bin/plait`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExistingLink {
    /// Nothing exists at the link path.
    Missing,
    /// A symlink whose resolved target is strictly inside Plait's host releases directory.
    ManagedSymlink { matches_target: bool },
    /// A symlink pointing outside Plait's host releases directory.
    ForeignSymlink,
    /// A regular file at the link path.
    RegularFile,
    /// A directory at the link path.
    Directory,
    /// Another non-symlink entry (such as a FIFO or socket).
    Other,
}

/// Whether `ensure_cli_link` may create a missing `~/.local/bin/plait` link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliLinkPolicy {
    /// Create when missing, repoint when managed, refuse/warn on foreign entries.
    CreateOrFollow,
    /// Only repoint or remove an existing managed symlink; never create one.
    FollowOnly,
}

/// What to do with `~/.local/bin/plait`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkAction {
    /// Create or atomically repoint the symlink to the release's `bin/plait`.
    Link,
    /// Leave the path untouched.
    Leave,
    /// Remove a managed symlink so it never points into a deleted release.
    Remove,
    /// Leave untouched and warn or refuse because Plait does not manage this entry.
    Refuse,
}

/// Result of attempting to apply `decide_cli_link`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliLinkOutcome {
    Linked,
    Removed,
    Unchanged,
    Warned(String),
}

/// Pure decision logic for `~/.local/bin/plait`: existing link state, policy,
/// and whether the target release includes a regular executable `bin/plait`.
pub fn decide_cli_link(
    existing: &ExistingLink,
    policy: CliLinkPolicy,
    target_present: bool,
) -> LinkAction {
    use CliLinkPolicy::*;
    use ExistingLink::*;
    use LinkAction::*;
    match (policy, target_present, existing) {
        (_, false, ManagedSymlink { .. }) => Remove,
        (_, false, _) => Leave,
        (
            CreateOrFollow,
            true,
            Missing
            | ManagedSymlink {
                matches_target: false,
            },
        ) => Link,
        (
            CreateOrFollow,
            true,
            ManagedSymlink {
                matches_target: true,
            },
        ) => Leave,
        (CreateOrFollow, true, ForeignSymlink | RegularFile | Directory | Other) => Refuse,
        (
            FollowOnly,
            true,
            ManagedSymlink {
                matches_target: false,
            },
        ) => Link,
        (FollowOnly, true, _) => Leave,
    }
}

/// Resolves symlinks along `path` (like `readlink -m`), keeping any missing tail
/// normalized so both live symlinks and dangling links into deleted releases
/// match the canonical releases directory without looping forever.
fn resolve_path(path: &Path) -> PathBuf {
    resolve_path_depth(path, 0)
}

fn resolve_path_depth(path: &Path, depth: u8) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => resolved.push(prefix.as_os_str()),
            Component::RootDir => resolved.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(part) => {
                resolved.push(part);
                if let Ok(canonical) = fs::canonicalize(&resolved) {
                    resolved = canonical;
                } else if depth < 40
                    && fs::symlink_metadata(&resolved)
                        .is_ok_and(|meta| meta.file_type().is_symlink())
                    && let Ok(target) = fs::read_link(&resolved)
                {
                    let next = if target.is_absolute() {
                        target
                    } else {
                        resolved
                            .parent()
                            .unwrap_or_else(|| Path::new("/"))
                            .join(target)
                    };
                    resolved = resolve_path_depth(&next, depth + 1);
                }
            }
        }
    }
    resolved
}

fn resolve_symlink_target(link: &Path) -> io::Result<PathBuf> {
    let raw = fs::read_link(link)?;
    let absolute = if raw.is_absolute() {
        raw
    } else {
        link.parent().unwrap_or_else(|| Path::new("/")).join(raw)
    };
    Ok(resolve_path(&absolute))
}

/// Classifies what currently exists at `link` relative to `releases` and optional `target`.
pub fn inspect_cli_link(
    link: &Path,
    releases: &Path,
    target: Option<&Path>,
) -> io::Result<ExistingLink> {
    let metadata = match fs::symlink_metadata(link) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(ExistingLink::Missing);
        }
        Err(error) => return Err(error),
    };
    let kind = metadata.file_type();
    if !kind.is_symlink() {
        return Ok(if kind.is_file() {
            ExistingLink::RegularFile
        } else if kind.is_dir() {
            ExistingLink::Directory
        } else {
            ExistingLink::Other
        });
    }
    let resolved_target = resolve_symlink_target(link)?;
    let resolved_releases = resolve_path(releases);
    if resolved_target.starts_with(&resolved_releases) && resolved_target != resolved_releases {
        // Only the direct path counts as current: a link that reaches the
        // release through another release breaks when that one is pruned.
        let matches_target = target.is_some_and(|wanted| {
            fs::read_link(link).is_ok_and(|text| text.as_os_str() == wanted.as_os_str())
        });
        Ok(ExistingLink::ManagedSymlink { matches_target })
    } else {
        Ok(ExistingLink::ForeignSymlink)
    }
}

/// What pruning must keep for `~/.local/bin/plait`.
#[derive(Debug, PartialEq, Eq)]
pub enum CliKeep {
    /// No link into the releases, so it constrains nothing.
    Nothing,
    /// A direct link into this release directory (`<releases>/<build_id>`).
    Release(PathBuf),
    /// The link could not be inspected, or reaches a release indirectly, so
    /// any release could be on its path: prune nothing this time.
    Unknown,
}

pub fn cli_linked_release(link: &Path, releases: &Path) -> CliKeep {
    let metadata = match fs::symlink_metadata(link) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return CliKeep::Nothing,
        Err(_) => return CliKeep::Unknown,
    };
    if !metadata.file_type().is_symlink() {
        return CliKeep::Nothing;
    }
    let Ok(text) = fs::read_link(link) else {
        return CliKeep::Unknown;
    };
    // A relative link could pass through any directory.
    if !text.is_absolute() {
        return CliKeep::Unknown;
    }
    if let Ok(relative) = text.strip_prefix(releases) {
        // Only the exact text `<releases>/<id>/bin/plait` is a direct link.
        let parts: Vec<_> = relative.components().collect();
        if let [
            Component::Normal(id),
            Component::Normal(bin),
            Component::Normal(name),
        ] = parts.as_slice()
            && *bin == "bin"
            && *name == "plait"
            && text.as_os_str() == releases.join(id).join("bin/plait").as_os_str()
        {
            return CliKeep::Release(resolve_path(releases).join(id));
        }
        return CliKeep::Unknown;
    }
    // Elsewhere, it matters only if it reaches the releases another way.
    match resolve_symlink_target(link) {
        Ok(target) if !target.starts_with(resolve_path(releases)) => CliKeep::Nothing,
        _ => CliKeep::Unknown,
    }
}

/// Extracts `<releases>/<build_id>` when `executable` runs from
/// `<releases>/<build_id>/bin/plait-host`.
pub fn release_for_executable(releases: &Path, executable: &Path) -> Option<PathBuf> {
    let exe = executable.canonicalize().ok()?;
    let root = releases.canonicalize().ok()?;
    let relative = exe.strip_prefix(&root).ok()?;
    let parts: Vec<_> = relative.components().collect();
    if let [
        Component::Normal(id),
        Component::Normal(bin),
        Component::Normal(host),
    ] = parts.as_slice()
        && *bin == "bin"
        && *host == "plait-host"
        && valid_build_id(&id.to_string_lossy())
    {
        return Some(releases.join(id));
    }
    None
}

pub(crate) fn is_executable_file(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_file() && metadata.permissions().mode() & 0o111 != 0),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Atomically replaces `link` with a symlink pointing to `target`.
pub(crate) fn replace_symlink(target: &Path, link: &Path, releases: &Path) -> io::Result<()> {
    let parent = link
        .parent()
        .ok_or_else(|| io::Error::other("symlink path has no parent"))?;
    fs::create_dir_all(parent)?;
    // Where nothing exists, create in place: a rename would overwrite a file
    // another installer put there after the caller looked.
    match symlink(target, link) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
        Err(error) => {
            // Something appeared there; replace it only if it is ours.
            if !matches!(
                inspect_cli_link(link, releases, None)?,
                ExistingLink::ManagedSymlink { .. }
            ) {
                return Err(error);
            }
        }
    }
    let staged = parent.join(unique("plait-link"));
    symlink(target, &staged)?;
    if let Err(error) = fs::rename(&staged, link) {
        let _ = fs::remove_file(&staged);
        return Err(error);
    }
    Ok(())
}

fn refusal_reason(link: &Path, existing: &ExistingLink) -> String {
    match existing {
        ExistingLink::ForeignSymlink => format!(
            "Refused to replace {}: it is already a symlink that does not point to a Plait host release. Remove or move it first.",
            link.display()
        ),
        ExistingLink::Directory => format!(
            "Refused to replace {}: a folder already exists there. Remove or move it first.",
            link.display()
        ),
        _ => format!(
            "Refused to replace {}: a file already exists there. Remove or move it first.",
            link.display()
        ),
    }
}

fn installed_build_id(layout: &Layout) -> Option<String> {
    let bytes = fs::read(layout.host_base.join("installed.json")).ok()?;
    let installed: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    installed["build_id"]
        .as_str()
        .filter(|id| valid_build_id(id))
        .map(str::to_owned)
}

/// Links `~/.local/bin/plait` to the installed host release's `bin/plait`.
/// Refuses to overwrite an existing entry that is not a symlink into Plait's host releases.
pub fn install_cli_command(home: &Path) -> Result<String, String> {
    install_cli_command_with(home, legacy_install())
}

fn install_cli_command_with(home: &Path, legacy: bool) -> Result<String, String> {
    if legacy {
        return Err(MIGRATE_CLI.into());
    }
    let layout = Layout::for_user(home);
    let Some(build_id) = installed_build_id(&layout) else {
        return Err(
            "No installed Plait host release was found. Open an installed Plait.app first so it sets up its local host."
                .into(),
        );
    };
    let target = layout.cli_executable(&build_id);
    if !is_executable_file(&target)
        .map_err(|error| format!("Could not inspect the installed plait command: {error}"))?
    {
        return Err(
            "The installed host release does not include the plait command. Update Plait first."
                .into(),
        );
    }
    let existing = inspect_cli_link(&layout.cli_link, &layout.releases_dir(), Some(&target))
        .map_err(|error| format!("Could not inspect ~/.local/bin/plait: {error}"))?;
    match decide_cli_link(&existing, CliLinkPolicy::CreateOrFollow, true) {
        LinkAction::Link => {
            replace_symlink(&target, &layout.cli_link, &layout.releases_dir())
                .map_err(|error| format!("Could not link ~/.local/bin/plait: {error}"))?;
            Ok(CLI_LINKED_MESSAGE.into())
        }
        LinkAction::Leave => Ok(CLI_LINKED_MESSAGE.into()),
        LinkAction::Refuse => Err(refusal_reason(&layout.cli_link, &existing)),
        LinkAction::Remove => unreachable!("target is present"),
    }
}

/// Carries out `decide_cli_link` for `release` under `releases`.
/// Foreign entries and filesystem errors return `Warned` rather than failing an install or update.
pub fn apply_cli_link(
    link: &Path,
    releases: &Path,
    release: &Path,
    policy: CliLinkPolicy,
) -> CliLinkOutcome {
    let target = release.join("bin/plait");
    let target_present = match is_executable_file(&target) {
        Ok(present) => present,
        Err(error) => {
            return CliLinkOutcome::Warned(format!(
                "could not inspect {}: {error}",
                target.display()
            ));
        }
    };
    let existing =
        match inspect_cli_link(link, releases, target_present.then_some(target.as_path())) {
            Ok(existing) => existing,
            Err(error) => {
                return CliLinkOutcome::Warned(format!(
                    "could not inspect {}: {error}",
                    link.display()
                ));
            }
        };
    match decide_cli_link(&existing, policy, target_present) {
        LinkAction::Link => match replace_symlink(&target, link, releases) {
            Ok(()) => CliLinkOutcome::Linked,
            Err(error) => {
                CliLinkOutcome::Warned(format!("could not link {}: {error}", link.display()))
            }
        },
        LinkAction::Remove => match fs::remove_file(link) {
            Ok(()) => CliLinkOutcome::Removed,
            Err(error) => CliLinkOutcome::Warned(format!(
                "could not remove stale {}: {error}",
                link.display()
            )),
        },
        LinkAction::Refuse => CliLinkOutcome::Warned(refusal_reason(link, &existing)),
        LinkAction::Leave => CliLinkOutcome::Unchanged,
    }
}

/// Best-effort maintenance of `link` (normally `~/.local/bin/plait`) for `release`.
/// Never fails an install or update: foreign entries and errors print one warning line.
pub fn ensure_cli_link(link: &Path, releases: &Path, release: &Path, policy: CliLinkPolicy) {
    if let CliLinkOutcome::Warned(message) = apply_cli_link(link, releases, release, policy) {
        eprintln!("Warning: {message}");
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let parent = path.parent().ok_or_else(|| invalid("path has no parent"))?;
    fs::create_dir_all(parent)?;
    let next = parent.join(unique("write"));
    fs::write(&next, bytes)?;
    fs::rename(&next, path).inspect_err(|_| {
        let _ = fs::remove_file(&next);
    })?;
    Ok(())
}

/// Unpacks a host archive as an immutable release and records it as installed.
/// A release that already exists is reused: a running host keeps its files.
pub fn install_host(layout: &Layout, archive: &Path, build_id: &str) -> Result<PathBuf, Error> {
    if !valid_build_id(build_id) {
        return Err(invalid("invalid host build identity"));
    }
    let releases = layout.host_base.join("releases");
    fs::create_dir_all(&releases)?;
    let release = releases.join(build_id);
    if !release.exists() {
        let staging = releases.join(unique("staging"));
        fs::create_dir(&staging)?;
        let result = unpack_host(archive, &staging, build_id, &release);
        let _ = fs::remove_dir_all(&staging);
        result?;
    }
    write_atomic(
        &layout.host_base.join("installed.json"),
        &fs::read(release.join("component.json"))?,
    )?;
    Ok(layout.executable(build_id))
}

fn unpack_host(
    archive: &Path,
    staging: &Path,
    build_id: &str,
    release: &Path,
) -> Result<(), Error> {
    run(Command::new("/usr/bin/tar")
        .arg("-xzf")
        .arg(archive)
        .arg("-C")
        .arg(staging))?;
    let unpacked = staging.join(build_id);
    let component: serde_json::Value =
        serde_json::from_slice(&fs::read(unpacked.join("component.json"))?)
            .map_err(|error| invalid(error.to_string()))?;
    if component["component"] != "host" || component["build_id"] != build_id {
        return Err(invalid("host archive does not match its build identity"));
    }
    fs::rename(&unpacked, release)?;
    // Read-only after the move: renaming a directory needs write access to it.
    run(Command::new("/bin/chmod").args(["-R", "a-w"]).arg(release))?;
    Ok(())
}

fn uid() -> u32 {
    unsafe { libc::geteuid() }
}

fn service() -> String {
    format!("gui/{}/{LABEL}", uid())
}

fn loaded() -> bool {
    Command::new("/bin/launchctl")
        .args(["print", &service()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The executable launchd runs for the host service, if it is loaded.
pub fn running_program() -> Option<PathBuf> {
    let output = Command::new("/bin/launchctl")
        .args(["print", &service()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("\tprogram = "))
        .map(PathBuf::from)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn agent_plist(program: &Path) -> String {
    let program = escape(&program.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>{LABEL}</string>
	<key>ProgramArguments</key><array><string>{program}</string><string>run-user</string></array>
	<key>RunAtLoad</key><true/>
	<key>AbandonProcessGroup</key><true/>
	<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
	<key>ThrottleInterval</key><integer>10</integer>
	<key>ProcessType</key><string>Standard</string>
	<key>EnvironmentVariables</key><dict><key>PATH</key><string>/usr/bin:/bin:/usr/sbin:/sbin</string></dict>
</dict>
</plist>
"#
    )
}

/// Restarts the host service on `program`. Callers check `active_runs` first:
/// a run admitted during the restart is marked interrupted, never replayed.
pub fn activate(layout: &Layout, program: &Path) -> Result<(), Error> {
    if legacy_install() {
        return Err(Error::Unsupported(MIGRATE.into()));
    }
    write_atomic(&layout.agent, agent_plist(program).as_bytes())?;
    if running_program().as_deref() == Some(program) {
        follow_cli_link(layout, program);
        return Ok(());
    }
    if loaded() {
        let _ = Command::new("/bin/launchctl")
            .args(["bootout", &service()])
            .stdin(Stdio::null())
            .output();
        wait(50, || !loaded())
            .ok_or_else(|| Error::Unsupported("The running host did not stop.".into()))?;
    }
    bootstrap(layout, program)?;
    follow_cli_link(layout, program);
    Ok(())
}

fn follow_cli_link(layout: &Layout, program: &Path) {
    if let Some(release) = program.parent().and_then(Path::parent) {
        ensure_cli_link(
            &layout.cli_link,
            &layout.releases_dir(),
            release,
            CliLinkPolicy::FollowOnly,
        );
    }
}

/// Registers the host service on first launch. Unlike `activate`, it never
/// stops a loaded service: if one appeared meanwhile, it is left running.
pub fn register(layout: &Layout, program: &Path) -> Result<(), Error> {
    if legacy_install() {
        return Err(Error::Unsupported(MIGRATE.into()));
    }
    if loaded() {
        return Ok(());
    }
    write_atomic(&layout.agent, agent_plist(program).as_bytes())?;
    bootstrap(layout, program)
}

/// Loads the written service definition and waits until its host answers.
fn bootstrap(layout: &Layout, program: &Path) -> Result<(), Error> {
    run(Command::new("/bin/launchctl")
        .args(["bootstrap", &format!("gui/{}", uid())])
        .arg(&layout.agent))?;
    let answers = || {
        Command::new(program)
            .arg("status")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    wait(100, answers)
        .ok_or_else(|| Error::Unsupported("The new host did not answer after starting.".into()))
}

fn wait(tries: u32, mut done: impl FnMut() -> bool) -> Option<()> {
    for _ in 0..tries {
        if done() {
            return Some(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    None
}

/// Removes releases other than those containing `keep` or targeted by `~/.local/bin/plait`;
/// each release is 300+ MB.
pub fn prune(layout: &Layout, keep: &[&Path]) {
    let releases = layout.releases_dir();
    let Ok(entries) = fs::read_dir(&releases) else {
        return;
    };
    let cli_release = match cli_linked_release(&layout.cli_link, &releases) {
        CliKeep::Nothing => None,
        CliKeep::Release(release) => Some(release),
        CliKeep::Unknown => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let resolved = resolve_path(&path);
        let kept = keep
            .iter()
            .any(|kept| kept.starts_with(&path) || resolve_path(kept).starts_with(&resolved))
            || cli_release.as_deref() == Some(resolved.as_path());
        if !path.is_dir() || hidden || kept {
            continue;
        }
        let _ = Command::new("/bin/chmod")
            .args(["-R", "u+w"])
            .arg(&path)
            .status();
        let _ = fs::remove_dir_all(&path);
    }
}

/// Count persisted active threads and conservatively guard live runner locks.
/// A runner can still hold a checkout after an event gap marked its thread interrupted.
pub fn active_runs(store: &Path) -> Result<u64, Error> {
    active_runs_with(store, |database| {
        run(Command::new("/usr/bin/sqlite3")
            .args(["-cmd", "PRAGMA query_only=1"])
            .arg(database)
            .arg(ACTIVE_RUNS_QUERY))
    })
}

const ACTIVE_RUNS_QUERY: &str = "SELECT count(*) AS active FROM threads WHERE json_extract(snapshot,'$.status') IN ('running','awaiting_approval')";

#[cfg(target_os = "linux")]
pub(super) fn active_runs_with_node(store: &Path, node: &Path) -> Result<u64, Error> {
    const COUNT: &str = "const { DatabaseSync } = require('node:sqlite');
        const db = new DatabaseSync(process.argv[1], { readOnly: true });
        console.log(db.prepare(process.argv[2]).get().active);";
    active_runs_with(store, |database| {
        run(Command::new(node)
            .env_remove("NODE_OPTIONS")
            .args(["--input-type=commonjs", "-e", COUNT, "--"])
            .arg(database)
            .arg(ACTIVE_RUNS_QUERY))
    })
}

fn active_runs_with(
    store: &Path,
    query: impl FnOnce(&Path) -> Result<String, Error>,
) -> Result<u64, Error> {
    let database = store.join("host.sqlite");
    let count = if database.try_exists()? {
        query(&database)?
            .trim()
            .parse()
            .map_err(|_| invalid("could not read active runs"))?
    } else {
        0
    };
    if count > 0 {
        return Ok(count);
    }
    live_runner_locks(store)
}

#[cfg(unix)]
fn live_runner_locks(store: &Path) -> Result<u64, Error> {
    use std::os::fd::AsRawFd;
    let entries = match fs::read_dir(store.join("runners")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error.into()),
    };
    let mut count = 0;
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "lock") {
            continue;
        }
        let file = match fs::File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::WouldBlock {
                return Err(error.into());
            }
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(not(unix))]
fn live_runner_locks(_store: &Path) -> Result<u64, Error> {
    Ok(0)
}

/// Installs an offered release's host for this machine. Used by `plait-host update`.
pub fn apply_host_update(offer: &Offer, home: &Path) -> Result<PathBuf, Error> {
    let layout = Layout::for_user(home);
    let artifact = offer.manifest.host().ok_or_else(|| {
        Error::Unsupported(format!(
            "This release has no host for {}.",
            super::platform()
        ))
    })?;
    if legacy_install() {
        return Err(Error::Unsupported(MIGRATE.into()));
    }
    let runs = active_runs(&layout.store)?;
    if runs > 0 {
        return Err(Error::Busy(runs));
    }
    let cache = layout.cache.join(format!("host-{}", offer.version));
    let archive = super::download(offer, artifact, &cache)?;
    let program = install_host(&layout, &archive, &offer.manifest.host_build_id)?;
    let runs = active_runs(&layout.store)?;
    if runs > 0 {
        return Err(Error::Busy(runs));
    }
    activate(&layout, &program)?;
    prune(&layout, &[&program]);
    let _ = fs::remove_dir_all(&cache);
    Ok(program)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path =
            plait_test_support::temp_dir().join(format!("plait-update-{name}{}", unique("")));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn host_archive(root: &Path, build_id: &str, component_id: &str) -> PathBuf {
        let source = root.join("source");
        fs::create_dir_all(source.join(build_id).join("bin")).unwrap();
        fs::write(
            source.join(build_id).join("component.json"),
            serde_json::to_vec(&serde_json::json!({"component": "host", "build_id": component_id}))
                .unwrap(),
        )
        .unwrap();
        let archive = root.join(format!("{component_id}.tar.gz"));
        run(Command::new("/usr/bin/tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&source)
            .arg(build_id))
        .unwrap();
        fs::remove_dir_all(&source).unwrap();
        archive
    }

    fn cleanup(root: &Path) {
        let _ = Command::new("/bin/chmod")
            .args(["-R", "u+w"])
            .arg(root)
            .status();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn host_releases_install_once_read_only_and_prune_unused_ones() {
        let root = scratch("host");
        let layout = Layout::for_user(&root.join("home"));
        let first = "0.1.0-0000000000000000000a";
        let second = "0.1.0-0000000000000000000b";
        let program = install_host(&layout, &host_archive(&root, first, first), first).unwrap();
        assert_eq!(program, layout.executable(first));
        let release = layout.host_base.join("releases").join(first);
        assert!(fs::metadata(&release).unwrap().permissions().readonly());
        // Reinstalling keeps the existing, possibly running, release.
        install_host(&layout, &root.join("missing.tar.gz"), first).unwrap();

        let next = install_host(&layout, &host_archive(&root, second, second), second).unwrap();
        let installed: serde_json::Value =
            serde_json::from_slice(&fs::read(layout.host_base.join("installed.json")).unwrap())
                .unwrap();
        assert_eq!(installed["build_id"], second);
        prune(&layout, &[&next]);
        assert!(!release.exists());
        assert!(layout.host_base.join("releases").join(second).exists());
        cleanup(&root);
    }

    #[test]
    fn host_archives_must_match_their_signed_build() {
        let root = scratch("mismatch");
        let layout = Layout::for_user(&root.join("home"));
        let claimed = "0.1.0-0000000000000000000c";
        let archive = host_archive(&root, claimed, "0.1.0-0000000000000000000d");
        assert!(matches!(
            install_host(&layout, &archive, claimed),
            Err(Error::Invalid(_))
        ));
        assert!(!layout.host_base.join("releases").join(claimed).exists());
        assert!(matches!(
            install_host(&layout, &archive, "../escape"),
            Err(Error::Invalid(_))
        ));
        cleanup(&root);
    }

    #[test]
    fn agent_definition_escapes_the_program_path() {
        let plist = agent_plist(Path::new("/Users/a&b/<Host>/bin/plait-host"));
        assert!(plist.contains("<string>/Users/a&amp;b/&lt;Host&gt;/bin/plait-host</string>"));
        assert!(plist.contains("<string>run-user</string>"));
        assert!(plist.contains("<key>AbandonProcessGroup</key><true/>"));
    }

    #[test]
    fn active_runs_counts_running_and_waiting_threads() {
        let root = scratch("runs");
        assert_eq!(active_runs(&root).unwrap(), 0);
        let database = root.join("host.sqlite");
        run(Command::new("/usr/bin/sqlite3").arg(&database).arg(
            "PRAGMA journal_mode=WAL; CREATE TABLE threads (id TEXT, snapshot TEXT); INSERT INTO threads VALUES \
             ('a','{\"status\":\"running\"}'),('b','{\"status\":\"awaiting_approval\"}'),('c','{\"status\":\"idle\"}');",
        ))
        .unwrap();
        assert_eq!(active_runs(&root).unwrap(), 2);
        cleanup(&root);
    }
}

#[cfg(all(test, unix))]
mod runner_lock_tests {
    use super::*;
    use std::os::fd::AsRawFd;

    #[test]
    fn active_runs_waits_for_a_live_runner_after_interruption() {
        let root = plait_test_support::temp_dir().join(unique("runner-lock-test"));
        fs::create_dir_all(root.join("runners")).unwrap();
        run(Command::new("/usr/bin/sqlite3").arg(root.join("host.sqlite")).arg(
            "CREATE TABLE threads (id TEXT, snapshot TEXT); INSERT INTO threads VALUES ('a', '{\"status\":\"interrupted\"}');",
        )).unwrap();
        let lock = fs::File::create(root.join("runners/run.lock")).unwrap();
        assert_eq!(
            unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
            0
        );
        assert_eq!(active_runs(&root).unwrap(), 1);
        drop(lock);
        assert_eq!(active_runs(&root).unwrap(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(all(test, unix))]
mod cli_link_tests {
    use super::*;

    const FIRST: &str = "0.1.0-0000000000000000000a";
    const SECOND: &str = "0.1.0-0000000000000000000b";

    fn scratch(name: &str) -> PathBuf {
        let path = plait_test_support::temp_dir().join(format!("plait-cli-{name}{}", unique("")));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn cli_linked_release_trusts_only_the_exact_direct_path() {
        let root = scratch("classify");
        let layout = Layout::for_user(&root.join("home"));
        write_release(&layout, FIRST, true);
        let releases = layout.releases_dir();
        let tools = root.join("tools");
        fs::create_dir_all(&tools).unwrap();
        fs::write(tools.join("plait"), "").unwrap();
        fs::create_dir_all(layout.cli_link.parent().unwrap()).unwrap();
        let direct = releases.join(FIRST).join("bin/plait");
        let mut trailing = direct.clone().into_os_string();
        trailing.push("/");
        // Text that starts in a release and climbs out to the tool.
        let release_dir = releases.join(FIRST);
        let mut through = release_dir.clone();
        for _ in release_dir.components().skip(1) {
            through.push("..");
        }
        through.push(tools.strip_prefix("/").unwrap().join("plait"));
        for (text, expected) in [
            (
                direct.clone(),
                CliKeep::Release(resolve_path(&releases).join(FIRST)),
            ),
            (PathBuf::from(trailing), CliKeep::Unknown),
            (PathBuf::from("../share/plait/bin/plait"), CliKeep::Unknown),
            (through, CliKeep::Unknown),
            (tools.join("plait"), CliKeep::Nothing),
        ] {
            let _ = fs::remove_file(&layout.cli_link);
            symlink(&text, &layout.cli_link).unwrap();
            assert_eq!(
                cli_linked_release(&layout.cli_link, &releases),
                expected,
                "{text:?}"
            );
        }
        fs::remove_file(&layout.cli_link).unwrap();
        assert_eq!(
            cli_linked_release(&layout.cli_link, &releases),
            CliKeep::Nothing
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn write_release(layout: &Layout, build_id: &str, with_cli: bool) -> PathBuf {
        let host = layout.executable(build_id);
        fs::create_dir_all(host.parent().unwrap()).unwrap();
        fs::write(&host, "host").unwrap();
        fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).unwrap();
        if with_cli {
            let cli = layout.cli_executable(build_id);
            fs::write(&cli, "cli").unwrap();
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::write(
            layout.host_base.join("installed.json"),
            format!(r#"{{"component":"host","build_id":"{build_id}"}}"#),
        )
        .unwrap();
        host
    }

    #[test]
    fn decide_cli_link_covers_every_existing_state_and_policy() {
        use CliLinkPolicy::*;
        use ExistingLink::*;
        use LinkAction::*;
        let same = ManagedSymlink {
            matches_target: true,
        };
        let other = ManagedSymlink {
            matches_target: false,
        };
        let cases = [
            // Release includes bin/plait, CreateOrFollow (Linux ensure & Mac palette).
            (&Missing, CreateOrFollow, true, Link),
            (&same, CreateOrFollow, true, Leave),
            (&other, CreateOrFollow, true, Link),
            (&ForeignSymlink, CreateOrFollow, true, Refuse),
            (&RegularFile, CreateOrFollow, true, Refuse),
            (&Directory, CreateOrFollow, true, Refuse),
            (&Other, CreateOrFollow, true, Refuse),
            // Release includes bin/plait, FollowOnly (Mac updates).
            (&Missing, FollowOnly, true, Leave),
            (&same, FollowOnly, true, Leave),
            (&other, FollowOnly, true, Link),
            (&ForeignSymlink, FollowOnly, true, Leave),
            (&RegularFile, FollowOnly, true, Leave),
            (&Directory, FollowOnly, true, Leave),
            (&Other, FollowOnly, true, Leave),
            // Release has no bin/plait: both policies remove managed links and leave everything else.
            (&Missing, CreateOrFollow, false, Leave),
            (&same, CreateOrFollow, false, Remove),
            (&other, CreateOrFollow, false, Remove),
            (&ForeignSymlink, CreateOrFollow, false, Leave),
            (&RegularFile, CreateOrFollow, false, Leave),
            (&Directory, CreateOrFollow, false, Leave),
            (&Other, CreateOrFollow, false, Leave),
            (&Missing, FollowOnly, false, Leave),
            (&same, FollowOnly, false, Remove),
            (&other, FollowOnly, false, Remove),
            (&ForeignSymlink, FollowOnly, false, Leave),
            (&RegularFile, FollowOnly, false, Leave),
            (&Directory, FollowOnly, false, Leave),
            (&Other, FollowOnly, false, Leave),
        ];
        for (existing, policy, target_present, expected) in cases {
            assert_eq!(
                decide_cli_link(existing, policy, target_present),
                expected,
                "{existing:?} policy={policy:?} target_present={target_present}"
            );
        }
    }

    #[test]
    fn inspect_cli_link_classifies_resolved_targets_and_entry_kinds() {
        let root = scratch("inspect");
        let home = root.join("home");
        let layout = Layout::for_user(&home);
        write_release(&layout, FIRST, true);
        let first_cli = layout.cli_executable(FIRST);
        let second_cli = layout.cli_executable(SECOND);
        let releases = layout.releases_dir();
        fs::create_dir_all(layout.cli_link.parent().unwrap()).unwrap();

        // Missing
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&first_cli)).unwrap(),
            ExistingLink::Missing
        );

        // Relative symlink from ~/.local/bin into releases (matching target and different target).
        let relative = Path::new("../../Library/Application Support/Plait/Host/releases")
            .join(FIRST)
            .join("bin/plait");
        symlink(&relative, &layout.cli_link).unwrap();
        // Only the direct path is current, so a relative link gets rewritten.
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&first_cli)).unwrap(),
            ExistingLink::ManagedSymlink {
                matches_target: false
            }
        );
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&second_cli)).unwrap(),
            ExistingLink::ManagedSymlink {
                matches_target: false
            }
        );

        // Symlink inside releases that redirects outside releases resolves as ForeignSymlink.
        fs::remove_file(&layout.cli_link).unwrap();
        let outside = root.join("external");
        fs::create_dir_all(&outside).unwrap();
        let escape = releases.join("escape");
        symlink(&outside, &escape).unwrap();
        symlink(escape.join("plait"), &layout.cli_link).unwrap();
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&first_cli)).unwrap(),
            ExistingLink::ForeignSymlink
        );

        // Regular file and directory are distinct non-symlink kinds.
        fs::remove_file(&layout.cli_link).unwrap();
        fs::write(&layout.cli_link, "custom").unwrap();
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&first_cli)).unwrap(),
            ExistingLink::RegularFile
        );
        fs::remove_file(&layout.cli_link).unwrap();
        fs::create_dir(&layout.cli_link).unwrap();
        assert_eq!(
            inspect_cli_link(&layout.cli_link, &releases, Some(&first_cli)).unwrap(),
            ExistingLink::Directory
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn install_cli_command_links_updates_refuses_foreign_and_detects_legacy() {
        let root = scratch("install");
        let home = root.join("home");
        let layout = Layout::for_user(&home);
        assert!(
            install_cli_command_with(&home, true)
                .unwrap_err()
                .contains("migrated")
        );
        assert!(
            install_cli_command_with(&home, false)
                .unwrap_err()
                .contains("No installed Plait host release")
        );

        write_release(&layout, FIRST, false);
        assert!(
            install_cli_command_with(&home, false)
                .unwrap_err()
                .contains("does not include the plait command")
        );

        write_release(&layout, FIRST, true);
        assert_eq!(
            install_cli_command_with(&home, false).unwrap(),
            CLI_LINKED_MESSAGE
        );
        assert_eq!(
            fs::read_link(&layout.cli_link).unwrap(),
            layout.cli_executable(FIRST)
        );
        // Repeating is idempotent.
        assert_eq!(
            install_cli_command_with(&home, false).unwrap(),
            CLI_LINKED_MESSAGE
        );

        // Moving to a newer installed release repoints the managed link.
        write_release(&layout, SECOND, true);
        assert_eq!(
            install_cli_command_with(&home, false).unwrap(),
            CLI_LINKED_MESSAGE
        );
        assert_eq!(
            fs::read_link(&layout.cli_link).unwrap(),
            layout.cli_executable(SECOND)
        );

        // Existing foreign symlink (both live and dangling) is refused and untouched.
        fs::remove_file(&layout.cli_link).unwrap();
        let foreign = root.join("other/plait");
        symlink(&foreign, &layout.cli_link).unwrap();
        assert!(
            install_cli_command_with(&home, false)
                .unwrap_err()
                .contains("Refused")
        );
        assert_eq!(fs::read_link(&layout.cli_link).unwrap(), foreign);

        // Existing regular file is refused and untouched.
        fs::remove_file(&layout.cli_link).unwrap();
        fs::write(&layout.cli_link, "custom").unwrap();
        assert!(
            install_cli_command_with(&home, false)
                .unwrap_err()
                .contains("Refused")
        );
        assert_eq!(fs::read_to_string(&layout.cli_link).unwrap(), "custom");

        // Existing directory is refused and untouched.
        fs::remove_file(&layout.cli_link).unwrap();
        fs::create_dir(&layout.cli_link).unwrap();
        assert!(
            install_cli_command_with(&home, false)
                .unwrap_err()
                .contains("Refused")
        );
        assert!(layout.cli_link.is_dir());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn apply_cli_link_handles_create_follow_foreign_and_missing_binary() {
        let root = scratch("apply");
        let home = root.join("home");
        let layout = Layout::for_user(&home);
        let releases = layout.releases_dir();
        let first_release = releases.join(FIRST);
        let second_release = releases.join(SECOND);
        let older_id = "0.1.0-0000000000000000000c";
        let older_release = releases.join(older_id);
        write_release(&layout, FIRST, true);
        write_release(&layout, SECOND, true);
        write_release(&layout, older_id, false);

        // FollowOnly never creates a missing link.
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::FollowOnly
            ),
            CliLinkOutcome::Unchanged
        );
        assert!(fs::symlink_metadata(&layout.cli_link).is_err());

        // CreateOrFollow creates a missing link, then repoints managed links.
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &first_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Linked
        );
        assert_eq!(
            fs::read_link(&layout.cli_link).unwrap(),
            layout.cli_executable(FIRST)
        );
        // Deleting the previous release still lets FollowOnly repoint the dangling managed link.
        fs::remove_dir_all(&first_release).unwrap();
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::FollowOnly
            ),
            CliLinkOutcome::Linked
        );
        assert_eq!(
            fs::read_link(&layout.cli_link).unwrap(),
            layout.cli_executable(SECOND)
        );
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Unchanged
        );

        // Release without bin/plait removes a managed link.
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &older_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Removed
        );
        assert!(fs::symlink_metadata(&layout.cli_link).is_err());

        // Foreign symlink, regular file, and directory warn under CreateOrFollow and stay untouched.
        let escaped = releases.join("../other/plait");
        symlink(&escaped, &layout.cli_link).unwrap();
        assert!(matches!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Warned(_)
        ));
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::FollowOnly
            ),
            CliLinkOutcome::Unchanged
        );
        assert_eq!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &older_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Unchanged
        );
        assert_eq!(fs::read_link(&layout.cli_link).unwrap(), escaped);

        fs::remove_file(&layout.cli_link).unwrap();
        fs::write(&layout.cli_link, "user file").unwrap();
        assert!(matches!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Warned(_)
        ));
        assert_eq!(fs::read_to_string(&layout.cli_link).unwrap(), "user file");

        fs::remove_file(&layout.cli_link).unwrap();
        fs::create_dir(&layout.cli_link).unwrap();
        assert!(matches!(
            apply_cli_link(
                &layout.cli_link,
                &releases,
                &second_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Warned(_)
        ));
        assert!(layout.cli_link.is_dir());

        // Linking failure (parent is a regular file) warns instead of failing.
        let blocked_parent = root.join("not-a-dir");
        fs::write(&blocked_parent, "file").unwrap();
        assert!(matches!(
            apply_cli_link(
                &blocked_parent.join("plait"),
                &releases,
                &second_release,
                CliLinkPolicy::CreateOrFollow
            ),
            CliLinkOutcome::Warned(_)
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prune_keeps_release_linked_by_cli_and_release_for_executable_ignores_source() {
        let root = scratch("prune");
        let home = root.join("home");
        let layout = Layout::for_user(&home);
        let third = "0.1.0-0000000000000000000c";
        let first_host = write_release(&layout, FIRST, true);
        let second_host = write_release(&layout, SECOND, true);
        write_release(&layout, third, true);

        // Link ~/.local/bin/plait via a relative path into FIRST.
        fs::create_dir_all(layout.cli_link.parent().unwrap()).unwrap();
        let relative = Path::new("../../Library/Application Support/Plait/Host/releases")
            .join(FIRST)
            .join("bin/plait");
        symlink(&relative, &layout.cli_link).unwrap();

        // A relative link could pass through any release: prune nothing.
        prune(&layout, &[&second_host]);
        assert!(layout.releases_dir().join(third).exists());

        // A direct link keeps only its own release.
        fs::remove_file(&layout.cli_link).unwrap();
        symlink(
            layout.releases_dir().join(FIRST).join("bin/plait"),
            &layout.cli_link,
        )
        .unwrap();
        prune(&layout, &[&second_host]);
        assert!(layout.releases_dir().join(FIRST).exists());
        assert!(layout.releases_dir().join(SECOND).exists());
        assert!(!layout.releases_dir().join(third).exists());

        assert_eq!(
            release_for_executable(&layout.releases_dir(), &first_host),
            Some(layout.releases_dir().join(FIRST))
        );
        let source = root.join("source-host");
        fs::write(&source, "host").unwrap();
        assert_eq!(
            release_for_executable(&layout.releases_dir(), &source),
            None
        );

        fs::remove_dir_all(root).unwrap();
    }
}
