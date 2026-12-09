//! Linux host release installation and service activation.
use super::{Error, HostRelease, Version, invalid, valid_build_id};
use std::{
    fs,
    io::Read,
    os::unix::fs::{PermissionsExt, symlink},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn unique() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!(
        "{}-{}-{seq}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    )
}

pub fn running_build(home: &Path, executable: &Path) -> Result<String, Error> {
    let exe = executable.canonicalize()?;
    let root = home
        .join(".local/share/plait-host/releases")
        .canonicalize()
        .map_err(|_| source_error())?;
    let relative = exe.strip_prefix(root).map_err(|_| source_error())?;
    let parts: Vec<_> = relative.components().collect();
    if let [
        Component::Normal(id),
        Component::Normal(bin),
        Component::Normal(host),
    ] = parts.as_slice()
        && *bin == "bin"
        && *host == "plait-host"
    {
        let id = id.to_string_lossy();
        if valid_build_id(&id) {
            return Ok(id.into_owned());
        }
    }
    Err(source_error())
}
fn source_error() -> Error {
    Error::Unsupported(
        "This host was built from source; use scripts/install.sh --host or rebuild it.".into(),
    )
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Current,
    Offer(Version),
}
pub fn decide(
    release: &HostRelease,
    running: &str,
    current: Option<&Version>,
) -> Result<Decision, Error> {
    if release.build_id == running {
        return Ok(Decision::Current);
    }
    let version = Version::parse(
        release
            .tag
            .strip_prefix('v')
            .ok_or_else(|| invalid("invalid release tag"))?,
    )?;
    if current.is_some_and(|v| version < *v) {
        return Err(Error::Unsupported("Refusing to downgrade the host.".into()));
    }
    Ok(Decision::Offer(version))
}
fn run(command: &mut Command) -> Result<(), Error> {
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        return Err(Error::Unsupported(format!(
            "{:?} failed: {}",
            command.get_program(),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(())
}
fn idle(home: &Path, host: &Path) -> Result<(), Error> {
    let count = super::install::active_runs_with_node(
        &home.join(".local/share/plait"),
        &host.with_file_name("node"),
    )?;
    if count > 0 {
        return Err(Error::Busy(count));
    }
    Ok(())
}
fn download(release: &HostRelease, path: &Path) -> Result<(), Error> {
    if !release.url.starts_with("https://") {
        return Err(invalid("host download must use HTTPS"));
    }
    let output = super::curl()
        .args([
            "--max-time",
            "1800",
            "--max-filesize",
            &release.size.to_string(),
            "--output",
        ])
        .arg(path)
        .arg(&release.url)
        .output()?;
    if !output.status.success() {
        return Err(Error::Network(
            String::from_utf8_lossy(&output.stderr).trim().into(),
        ));
    }
    Ok(())
}

fn check_links(directory: &Path, root: &Path) -> Result<(), Error> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            if !entry
                .path()
                .canonicalize()
                .map_err(|_| invalid("invalid archive symlink"))?
                .starts_with(root)
            {
                return Err(invalid("archive symlink escapes its release"));
            }
        } else if kind.is_dir() {
            check_links(&entry.path(), root)?;
        }
    }
    Ok(())
}
fn stage(home: &Path, release: &HostRelease, archive: &Path) -> Result<PathBuf, Error> {
    if !valid_build_id(&release.build_id) {
        return Err(invalid("invalid host build identity"));
    }
    if fs::metadata(archive)?.len() != release.size
        || super::sha256_file(archive)? != release.sha256
    {
        return Err(invalid("host archive size or checksum mismatch"));
    }
    let releases = home.join(".local/share/plait-host/releases");
    fs::create_dir_all(&releases)?;
    let destination = releases.join(&release.build_id);
    if destination.exists() {
        return Ok(destination.join("bin/plait-host"));
    }
    let staging = releases.join(format!(".stage.{}", unique()));
    fs::create_dir(&staging)?;
    let result = (|| {
        run(Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(&staging))?;
        // The archive matched the signed manifest; these checks catch a wrong or damaged build.
        let unpacked = staging.join(&release.build_id);
        if fs::read_dir(&staging)?.count() != 1 {
            return Err(invalid("host archive has more than its release folder"));
        }
        let component: serde_json::Value =
            serde_json::from_slice(&fs::read(unpacked.join("component.json"))?)
                .map_err(|error| invalid(error.to_string()))?;
        if component["component"] != "host" || component["build_id"] != release.build_id {
            return Err(invalid("host archive does not match its build identity"));
        }
        check_links(&unpacked, &unpacked.canonicalize()?)?;
        let executable = unpacked.join("bin/plait-host");
        let metadata = fs::symlink_metadata(&executable)?;
        if !metadata.is_file() || metadata.permissions().mode() & 0o111 == 0 {
            return Err(invalid("host executable is missing or not executable"));
        }
        // Older host packages do not ship bin/plait; accept its absence, reject a corrupt entry.
        let cli = unpacked.join("bin/plait");
        match fs::symlink_metadata(&cli) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
            Ok(metadata) if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 => {}
            Ok(_) => return Err(invalid("plait command is not a regular executable file")),
        }
        match fs::rename(&unpacked, &destination) {
            Ok(()) => (),
            Err(_) if destination.exists() => (),
            Err(error) => return Err(error.into()),
        }
        Ok(destination.join("bin/plait-host"))
    })();
    let _ = fs::remove_dir_all(staging);
    result
}
const OWNER: &str = "plait-host.service";
const LISTENER: &str = "plait-host-tailnet.service";

/// The host installer and updater must look for units in the same environment.
pub fn systemd_user_directory() -> std::io::Result<PathBuf> {
    config_directory(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
    .map(|base| base.join("systemd/user"))
}

fn config_directory(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> std::io::Result<PathBuf> {
    let base = match xdg.filter(|value| !value.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(home.ok_or_else(|| std::io::Error::other("HOME is not set"))?)
            .join(".config"),
    };
    if !base.is_absolute() {
        return Err(std::io::Error::other(
            "configuration directory must be absolute",
        ));
    }
    Ok(base)
}

// An empty ExecStart clears earlier commands. Only edit a single effective command.
fn start_command(unit: &str) -> Result<std::ops::Range<usize>, &'static str> {
    let mut service = false;
    let mut command = None;
    let mut count = 0;
    let mut offset = 0;
    for physical in unit.split_inclusive('\n') {
        let line = physical.trim_ascii();
        let end = offset + physical.trim_ascii_end().len();
        offset += physical.len();
        if line.starts_with(['#', ';']) {
            continue;
        }
        if line.ends_with('\\') {
            return Err("cannot interpret a continued service line");
        }
        if line.starts_with('[') {
            service = line == "[Service]";
        } else if service
            && let Some((key, value)) = line.split_once('=')
            && key.trim_ascii_end() == "ExecStart"
        {
            let value = value.trim_ascii_start();
            if value.is_empty() {
                count = 0;
                command = None;
            } else {
                count += 1;
                command = Some(end - value.len()..end);
            }
        }
    }
    command
        .filter(|_| count == 1)
        .ok_or("expected one effective service ExecStart")
}

// Return the original token so quoting and escapes survive the rewrite.
fn unit_word(command: &str) -> Option<(&str, &str)> {
    let command = command.trim_start_matches([' ', '\t']);
    let first = command.chars().next()?;
    let end = if first == '"' || first == '\'' {
        let mut chars = command.char_indices().skip(1);
        loop {
            let (i, ch) = chars.next()?;
            if ch == first {
                break i + 1;
            }
            if ch == '\\' {
                chars.next()?;
            }
        }
    } else {
        command.find([' ', '\t']).unwrap_or(command.len())
    };
    let (word, rest) = command.split_at(end);
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((word, rest))
}

fn unquote(word: &str) -> &str {
    if word.starts_with(['"', '\'']) {
        &word[1..word.len() - 1]
    } else {
        word
    }
}

fn host_command(command: &str) -> Option<(&str, &str)> {
    let (path, args) = unit_word(command)?;
    let name = unquote(path);
    (name == "plait-host" || name.starts_with('/') && name.ends_with("/plait-host"))
        .then_some((path, args))
}

fn listener_executable(command: &str) -> Option<&str> {
    let (path, args) = host_command(command)?;
    let (operation, mut args) = unit_word(args)?;
    if unquote(operation) != "serve" {
        return None;
    }
    let mut tailnet = false;
    while !args.is_empty() {
        let (option, rest) = unit_word(args)?;
        args = match unquote(option) {
            "--tailnet" => {
                tailnet = true;
                rest
            }
            "--port" | "--store" => unit_word(rest)?.1,
            _ => return None,
        };
    }
    tailnet.then_some(path)
}

fn listener_text(owner: &str, listener: &str) -> Result<String, &'static str> {
    let (executable, _) = host_command(&owner[start_command(owner)?])
        .filter(|(_, args)| args.trim_ascii() == "run-user")
        .ok_or("cannot identify the installed host executable")?;
    let command = start_command(listener)?;
    let old = listener_executable(&listener[command.clone()])
        .ok_or("cannot identify the listener executable")?;
    let mut text = listener.to_owned();
    text.replace_range(command.start..command.start + old.len(), executable);
    Ok(text)
}

fn refresh_listener(directory: &Path, systemctl: &Path) -> Result<(), Error> {
    use std::io::{ErrorKind, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let listener = directory.join(LISTENER);
    let metadata = match fs::symlink_metadata(&listener) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
        Ok(m) if m.is_symlink() && fs::read_link(&listener)? == Path::new("/dev/null") => {
            return Ok(());
        }
        Ok(m) if !m.is_file() => {
            return Err(Error::Unsupported(
                "expected a regular listener unit".into(),
            ));
        }
        Ok(m) => m,
    };
    for parent in directory.ancestors().take(2) {
        if fs::symlink_metadata(parent)?.is_symlink() {
            return Err(Error::Unsupported(
                "refusing symlink in listener unit directory".into(),
            ));
        }
    }
    let owner = fs::read_to_string(directory.join(OWNER))?;
    let text = listener_text(&owner, &fs::read_to_string(&listener)?)
        .map_err(|message| Error::Unsupported(message.into()))?;
    let temp = directory.join(format!(".listener.{}", unique()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let result = (|| {
        file.set_permissions(metadata.permissions())?;
        file.write_all(text.as_bytes())?;
        fs::rename(&temp, &listener)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(temp);
        return Err(error.into());
    }
    run(Command::new(systemctl).args(["--user", "daemon-reload"]))?;
    run(Command::new(systemctl).args(["--user", "try-restart", LISTENER]))
}

fn switch(program: &Path, directory: &Path, systemctl: &Path) -> Result<(), Error> {
    run(Command::new(program).arg("install-service"))?;
    run(Command::new(systemctl).args(["--user", "restart", OWNER]))?;
    if let Err(error) = refresh_listener(directory, systemctl) {
        eprintln!("Warning: could not refresh {LISTENER}: {error}");
    }
    Ok(())
}
fn activate(
    new: &Path,
    old: &Path,
    directory: &Path,
    systemctl: &Path,
    ready: impl Fn() -> bool,
) -> Result<(), Error> {
    let result = switch(new, directory, systemctl).and_then(|()| {
        if ready() {
            Ok(())
        } else {
            Err(Error::Unsupported("The new host did not answer.".into()))
        }
    });
    if let Err(error) = result {
        return match switch(old, directory, systemctl) {
            Ok(()) => Err(Error::Unsupported(format!(
                "{error} Previous release was restarted."
            ))),
            Err(rollback) => Err(Error::Unsupported(format!(
                "{error} Rollback failed: {rollback}"
            ))),
        };
    }
    Ok(())
}
/// Activates `new` and points `bin/plait-host` at it. The link is staged
/// before activation, so only its final rename can fail afterwards, and then
/// the previous release is switched back so the service and the command agree.
fn activate_and_link(
    new: &Path,
    old: &Path,
    directory: &Path,
    systemctl: &Path,
    bin: &Path,
    ready: impl Fn() -> bool,
) -> Result<(), Error> {
    fs::create_dir_all(bin)?;
    let staged = bin.join(format!(".plait-host.{}", unique()));
    symlink(new, &staged)?;
    if let Err(error) = activate(new, old, directory, systemctl, ready) {
        return Err(with_leftover(error, &staged));
    }
    let Err(error) = fs::rename(&staged, bin.join("plait-host")) else {
        return Ok(());
    };
    let error = match switch(old, directory, systemctl) {
        Ok(()) => Error::Unsupported(format!(
            "Could not link ~/.local/bin/plait-host: {error}. Previous release was restarted."
        )),
        Err(rollback) => Error::Unsupported(format!(
            "Could not link ~/.local/bin/plait-host: {error}. Rollback failed: {rollback}"
        )),
    };
    Err(with_leftover(error, &staged))
}

/// Removes the staged link; if that fails too, says where it was left.
fn with_leftover(error: Error, staged: &Path) -> Error {
    match fs::remove_file(staged) {
        Ok(()) => error,
        Err(removal) => Error::Unsupported(format!(
            "{error} Could not remove {}: {removal}",
            staged.display()
        )),
    }
}

/// Whether the host on `socket` answers `host_info` as `build` before `limit`.
/// The restart stopped the previous process, so an answer from the old build
/// means the service did not switch.
fn answers_as(socket: &Path, build: &str, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if host_build(socket).as_deref() == Some(build) {
            return true;
        }
        thread::sleep(Duration::from_millis(250));
    }
    false
}

fn host_build(socket: &Path) -> Option<String> {
    use std::io::{BufRead, BufReader, Write};
    let mut stream = crate::local_socket::connect(socket).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.write_all(b"{\"op\":\"host_info\"}\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream)
        .take(64 * 1024)
        .read_line(&mut line)
        .ok()?;
    let reply: serde_json::Value = serde_json::from_str(&line).ok()?;
    reply["result"]["build_id"].as_str().map(str::to_owned)
}

fn prune_selected(name: &str, keep: &str, cli_keep: Option<&str>) -> bool {
    name != keep && cli_keep != Some(name) && valid_build_id(name)
}

fn prune_releases(releases: &Path, keep: &str, cli_link: &Path) -> Result<(), Error> {
    let cli_release = match super::install::cli_linked_release(cli_link, releases) {
        super::install::CliKeep::Nothing => None,
        super::install::CliKeep::Release(release) => Some(release),
        super::install::CliKeep::Unknown => return Ok(()),
    };
    let cli_keep = cli_release
        .as_deref()
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str());
    for entry in fs::read_dir(releases)?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if entry.file_type().is_ok_and(|t| t.is_dir()) && prune_selected(&name, keep, cli_keep) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

/// Ensures `~/.local/bin/plait` points to `build_id`'s `bin/plait` when present,
/// leaving unrelated files or symlinks untouched with a warning.
pub fn ensure_cli_link(home: &Path, build_id: &str) {
    let link = home.join(".local/bin/plait");
    let releases = home.join(".local/share/plait-host/releases");
    let release = releases.join(build_id);
    super::install::ensure_cli_link(
        &link,
        &releases,
        &release,
        super::install::CliLinkPolicy::CreateOrFollow,
    );
}

pub fn apply(home: &Path, old: &Path, release: &HostRelease) -> Result<PathBuf, Error> {
    idle(home, old)?;
    let base = home.join(".local/share/plait-host");
    fs::create_dir_all(&base)?;
    let temp = base.join(format!(".update.{}", unique()));
    fs::create_dir(&temp)?;
    let result = (|| {
        let archive = temp.join("host.tar.gz");
        download(release, &archive)?;
        let new = stage(home, release, &archive)?;
        idle(home, old)?;
        let directory = systemd_user_directory()?;
        let socket = home.join(".local/share/plait/host.sock");
        let bin = home.join(".local/bin");
        activate_and_link(&new, old, &directory, Path::new("systemctl"), &bin, || {
            answers_as(&socket, &release.build_id, Duration::from_secs(20))
        })?;
        ensure_cli_link(home, &release.build_id);
        let releases = base.join("releases");
        prune_releases(&releases, &release.build_id, &bin.join("plait"))?;
        Ok(new)
    })();
    let _ = fs::remove_dir_all(temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scratch() -> PathBuf {
        let path = plait_test_support::temp_dir().join(format!("plait-linux-update-{}", unique()));
        fs::create_dir_all(&path).unwrap();
        path
    }
    const OLD: &str = "0.1.0-00000000000000000001";
    const NEW: &str = "0.2.0-00000000000000000002";
    fn release(archive: &Path) -> HostRelease {
        HostRelease {
            tag: "v0.2.0".into(),
            build_id: NEW.into(),
            url: "https://example.invalid/host".into(),
            sha256: super::super::sha256_file(archive).unwrap(),
            size: fs::metadata(archive).unwrap().len(),
        }
    }
    fn fixture(root: &Path, executable: bool) -> PathBuf {
        let source = root.join("source");
        fs::create_dir_all(source.join(NEW).join("bin")).unwrap();
        fs::write(
            source.join(NEW).join("component.json"),
            format!(r#"{{"component":"host","build_id":"{NEW}"}}"#),
        )
        .unwrap();
        if executable {
            let host = source.join(NEW).join("bin/plait-host");
            fs::write(&host, "host").unwrap();
            fs::set_permissions(host, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let archive = root.join("host.tar.gz");
        assert!(
            Command::new("tar")
                .arg("-czf")
                .arg(&archive)
                .arg("-C")
                .arg(source)
                .arg(NEW)
                .status()
                .unwrap()
                .success()
        );
        archive
    }
    #[test]
    fn running_build_paths_and_symlinks() {
        let root = scratch();
        let executable = root
            .join(".local/share/plait-host/releases")
            .join(OLD)
            .join("bin/plait-host");
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, "").unwrap();
        let link = root.join("link");
        symlink(&executable, &link).unwrap();
        assert_eq!(running_build(&root, &link).unwrap(), OLD);
        assert!(running_build(&root, &root.join("link").parent().unwrap().join("source")).is_err());
        fs::write(root.join("source"), "").unwrap();
        assert!(running_build(&root, &root.join("source")).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn bundled_node_reads_active_threads_without_sqlite_cli() {
        let root = scratch();
        let store = root.join(".local/share/plait");
        fs::create_dir_all(&store).unwrap();
        let node = root.join("node");
        install_script(&node, "#!/bin/sh\nexec node \"$@\"\n");
        run(Command::new(&node).args(["-e", r#"const db = new (require('node:sqlite').DatabaseSync)(process.argv[1]); db.exec(`CREATE TABLE threads(snapshot TEXT); INSERT INTO threads VALUES ('{"status":"awaiting_approval"}');`);"#]).arg(store.join("host.sqlite"))).unwrap();
        assert!(matches!(
            idle(&root, &root.join("plait-host")),
            Err(Error::Busy(1))
        ));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn decisions_and_pruning() {
        let root = scratch();
        let archive = fixture(&root, true);
        let mut offer = release(&archive);
        assert_eq!(decide(&offer, NEW, None).unwrap(), Decision::Current);
        assert_eq!(
            decide(&offer, OLD, Some(&Version::parse("0.1.0").unwrap())).unwrap(),
            Decision::Offer(Version::parse("0.2.0").unwrap())
        );
        offer.tag = "v0.0.1".into();
        assert!(decide(&offer, OLD, Some(&Version::parse("0.1.0").unwrap())).is_err());
        assert!(prune_selected(OLD, NEW, None));
        assert!(!prune_selected(OLD, NEW, Some(OLD)));
        assert!(!prune_selected(NEW, NEW, None));
        assert!(!prune_selected(".stage.123", NEW, None));
        assert!(!prune_selected("other", NEW, None));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn stage_verifies_archive_and_keeps_existing_release() {
        let root = scratch();
        let archive = fixture(&root, true);
        let mut offer = release(&archive);
        offer.sha256 = "0".repeat(64);
        assert!(stage(&root, &offer, &archive).is_err());
        assert!(!root.join(".local/share/plait-host/releases").exists());
        offer = release(&archive);
        let program = stage(&root, &offer, &archive).unwrap();
        fs::write(&program, "kept").unwrap();
        stage(&root, &offer, &archive).unwrap();
        assert_eq!(fs::read_to_string(program).unwrap(), "kept");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn stage_rejects_missing_host() {
        let root = scratch();
        let archive = fixture(&root, false);
        assert!(stage(&root, &release(&archive), &archive).is_err());
        assert!(
            !root
                .join(".local/share/plait-host/releases")
                .join(NEW)
                .exists()
        );
        fs::remove_dir_all(root).unwrap();
    }
    /// Writes an executable script without this process ever holding it open
    /// for writing: a concurrent test's fork could inherit that descriptor, and
    /// running the script would then fail with ETXTBSY.
    fn install_script(path: &Path, body: &str) {
        let source = path.with_extension("source");
        fs::write(&source, body).unwrap();
        let copied = std::process::Command::new("/bin/cp")
            .arg(&source)
            .arg(path)
            .status()
            .unwrap();
        assert!(copied.success());
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[test]
    fn update_and_rollback_preserve_listener_activation() {
        // Rollback can also run before the candidate executes any code.
        for (candidate_exists, ready, ambiguous) in [
            (true, true, false),
            (true, false, false),
            (false, false, false),
            (true, true, true),
            (true, false, true),
        ] {
            let root = scratch();
            let old = root.join("old/plait-host");
            let new = root.join("new/plait-host");
            for host in [&new, &old] {
                fs::create_dir(host.parent().unwrap()).unwrap();
                install_script(
                    host,
                    &format!(
                        "#!/bin/sh\n[ \"$*\" = install-service ] || exit 1\necho '[Service]\nExecStart=\"{}\" run-user' > '{}'\n",
                        host.display(),
                        root.join(OWNER).display()
                    ),
                );
            }
            if !candidate_exists {
                fs::remove_file(&new).unwrap();
            }
            let listener = root.join(LISTENER);
            let original = if ambiguous {
                "[Service]\nExecStart=/custom\nExecStart=\"/previous/plait-host\" serve --tailnet\n"
            } else {
                "[Service]\r\nExecStart=\"/previous/plait-host\" serve --port 8130 --store \"/my store\" --tailnet\r\n"
            };
            fs::write(&listener, original).unwrap();
            let systemctl = root.join("systemctl");
            let log = root.join("calls");
            install_script(
                &systemctl,
                &format!("#!/bin/sh\necho \"$*\" >> '{}'\n", log.display()),
            );
            let result = activate(&new, &old, &root, &systemctl, || ready);
            if ready {
                result.unwrap();
            } else {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("Previous release was restarted")
                );
            }
            let calls = fs::read_to_string(log).unwrap();
            let expected = if ambiguous {
                "--user restart plait-host.service\n"
            } else {
                "--user restart plait-host.service\n--user daemon-reload\n--user try-restart plait-host-tailnet.service\n"
            };
            let switches = usize::from(candidate_exists) + usize::from(!ready);
            assert_eq!(calls, expected.repeat(switches));
            let host = if ready { new } else { old };
            let expected_text = if ambiguous {
                original.to_owned()
            } else {
                original.replace("/previous/plait-host", host.to_str().unwrap())
            };
            assert_eq!(fs::read_to_string(listener).unwrap(), expected_text);
            fs::remove_dir_all(root).unwrap();
        }
    }
    #[test]
    fn replacing_the_executable_preserves_other_unit_settings() {
        let owner = "[Service]\nExecStart=\"/a %%path/plait-host\" run-user";
        let listener = concat!(
            "[Unit]\r\n# ExecStart=/old/plait-host serve --tailnet\r\n[Service]\r\n",
            "ExecStart=/old/plait-host serve --tailnet\r\nExecStart=\r\n",
            " ExecStart = '/old host/plait-host'\tserve --store \"/my store\" --tailnet --port 8130\r\n",
            "Restart=no",
        );
        assert_eq!(
            listener_text(owner, listener).unwrap(),
            listener.replace("'/old host/plait-host'", "\"/a %%path/plait-host\"")
        );
        for owner in ["/unexpected", "/wrapper /host run-user"] {
            assert!(listener_text(&format!("[Service]\nExecStart={owner}"), listener).is_err());
        }
        for command in [
            "/custom-service",
            "/usr/bin/echo serve --tailnet",
            "/wrapper /old/plait-host serve --tailnet",
            "/old/plait-host serve --store '--tailnet'",
            "/old/plait-host serve --tailnet \\",
            "/old/plait-host serve --store \"unterminated",
        ] {
            assert!(listener_text(owner, &format!("[Service]\nExecStart={command}")).is_err());
        }
    }

    #[test]
    fn units_use_xdg_or_the_environment_home() {
        let home = Some("/environment/home".into());
        for xdg in [None, Some("".into())] {
            assert_eq!(
                config_directory(xdg, home.clone()).unwrap(),
                Path::new("/environment/home/.config")
            );
        }
        assert_eq!(
            config_directory(Some("/custom".into()), None).unwrap(),
            Path::new("/custom")
        );
        assert!(config_directory(Some("relative".into()), home).is_err());
        assert!(config_directory(None, None).is_err());
    }

    #[test]
    fn linked_listener_is_refused_without_modifying_the_target() {
        let root = scratch();
        fs::write(root.join(OWNER), "[Service]\nExecStart=/new run-user").unwrap();
        let target = root.join("personal.service");
        let text = "[Service]\nExecStart=/previous serve --tailnet\n";
        fs::write(&target, text).unwrap();
        let listener = root.join(LISTENER);
        symlink(&target, &listener).unwrap();
        let error = refresh_listener(&root, &root.join("must-not-run")).unwrap_err();
        assert!(error.to_string().contains("regular listener unit"));
        assert_eq!(fs::read_link(listener).unwrap(), target);
        assert_eq!(fs::read_to_string(target).unwrap(), text);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn absent_and_masked_listener_units_are_left_alone() {
        let root = scratch();
        let systemctl = root.join("must-not-run");
        refresh_listener(&root, &systemctl).unwrap();
        symlink("/dev/null", root.join(LISTENER)).unwrap();
        refresh_listener(&root, &systemctl).unwrap();
        assert_eq!(
            fs::read_link(root.join(LISTENER)).unwrap(),
            Path::new("/dev/null")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn activation_rolls_back_after_failed_start() {
        let root = scratch();
        let old = root.join("old");
        let new = root.join("new");
        let systemctl = root.join("systemctl");
        let log = root.join("log");
        for (path, body) in [
            (
                &old,
                format!("#!/bin/sh\necho old >> '{}'\n", log.display()),
            ),
            (&new, "#!/bin/sh\nexit 0\n".into()),
            (&systemctl, "#!/bin/sh\nexit 0\n".into()),
        ] {
            install_script(path, &body);
        }
        assert!(activate(&new, &old, &root, &systemctl, || false).is_err());
        assert_eq!(fs::read_to_string(log).unwrap(), "old\n");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_failed_host_link_after_activation_restarts_the_previous_release() {
        let root = scratch();
        let old = root.join("old");
        let new = root.join("new");
        let systemctl = root.join("systemctl");
        let log = root.join("log");
        for (path, body) in [
            (
                &old,
                format!("#!/bin/sh\necho old >> '{}'\n", log.display()),
            ),
            (
                &new,
                format!("#!/bin/sh\necho new >> '{}'\n", log.display()),
            ),
            (&systemctl, "#!/bin/sh\nexit 0\n".into()),
        ] {
            install_script(path, &body);
        }
        // A non-empty directory where the link goes makes the rename fail.
        let bin = root.join("bin");
        fs::create_dir_all(bin.join("plait-host/keep")).unwrap();
        let error = activate_and_link(&new, &old, &root, &systemctl, &bin, || true).unwrap_err();
        assert!(
            error.to_string().contains("Previous release was restarted"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(&log).unwrap(), "new\nold\n");
        // The staged link is removed and the directory is left as it was.
        let names: Vec<_> = fs::read_dir(&bin)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(names, ["plait-host"]);

        // With nothing in the way, the link points at the new release.
        fs::remove_dir_all(bin.join("plait-host")).unwrap();
        fs::write(&log, "").unwrap();
        activate_and_link(&new, &old, &root, &systemctl, &bin, || true).unwrap();
        assert_eq!(fs::read_link(bin.join("plait-host")).unwrap(), new);
        assert_eq!(fs::read_to_string(&log).unwrap(), "new\n");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn readiness_waits_for_the_new_build_to_answer() {
        use std::io::{BufRead, BufReader, Write};
        let root = scratch();
        let socket = root.join("host.sock");
        assert!(!answers_as(&socket, NEW, Duration::from_millis(300)));
        let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        // The client trusts only an owner-only socket, as the host makes it.
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&socket, fs::Permissions::from_mode(0o600)).unwrap();
        let server = thread::spawn(move || {
            for build in [OLD, NEW] {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert_eq!(line, "{\"op\":\"host_info\"}\n");
                writeln!(
                    &stream,
                    r#"{{"ok":true,"result":{{"build_id":"{build}"}}}}"#
                )
                .unwrap();
            }
        });
        // The first answer is the old build, still running; the second is the new one.
        assert!(answers_as(&socket, NEW, Duration::from_secs(5)));
        server.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    fn write_release_bins(releases: &Path, build: &str, with_cli: bool) -> PathBuf {
        let dir = releases.join(build).join("bin");
        fs::create_dir_all(&dir).unwrap();
        let host = dir.join("plait-host");
        fs::write(&host, "host").unwrap();
        fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).unwrap();
        if with_cli {
            let cli = dir.join("plait");
            fs::write(&cli, "cli").unwrap();
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        }
        host
    }

    #[test]
    fn ensure_cli_link_links_updates_and_leaves_foreign_entries_untouched() {
        let root = scratch();
        let bin = root.join(".local/bin");
        let releases = root.join(".local/share/plait-host/releases");
        let old_host = write_release_bins(&releases, OLD, true);
        let new_host = write_release_bins(&releases, NEW, true);
        let without_cli = "0.2.1-00000000000000000003";
        write_release_bins(&releases, without_cli, false);

        ensure_cli_link(&root, OLD);
        assert_eq!(
            fs::read_link(bin.join("plait")).unwrap(),
            old_host.with_file_name("plait")
        );

        ensure_cli_link(&root, NEW);
        assert_eq!(
            fs::read_link(bin.join("plait")).unwrap(),
            new_host.with_file_name("plait")
        );

        // Older release without bin/plait removes our managed link.
        ensure_cli_link(&root, without_cli);
        assert!(fs::symlink_metadata(bin.join("plait")).is_err());

        // Foreign regular file is left untouched.
        fs::write(bin.join("plait"), "user binary").unwrap();
        ensure_cli_link(&root, NEW);
        assert_eq!(
            fs::read_to_string(bin.join("plait")).unwrap(),
            "user binary"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prune_releases_keeps_release_targeted_by_cli_link() {
        let root = scratch();
        let bin = root.join(".local/bin");
        let releases = root.join(".local/share/plait-host/releases");
        let older = "0.0.9-00000000000000000000";
        write_release_bins(&releases, older, true);
        write_release_bins(&releases, OLD, true);
        write_release_bins(&releases, NEW, true);
        fs::create_dir_all(&bin).unwrap();
        // Relative symlink into OLD must protect OLD from pruning.
        symlink(
            format!("../share/plait-host/releases/{OLD}/bin/plait"),
            bin.join("plait"),
        )
        .unwrap();

        // A relative link could pass through any release: prune nothing.
        prune_releases(&releases, NEW, &bin.join("plait")).unwrap();
        assert!(releases.join(older).exists());

        // A direct link keeps only its own release.
        fs::remove_file(bin.join("plait")).unwrap();
        symlink(releases.join(OLD).join("bin/plait"), bin.join("plait")).unwrap();
        prune_releases(&releases, NEW, &bin.join("plait")).unwrap();
        assert!(releases.join(OLD).exists());
        assert!(releases.join(NEW).exists());
        assert!(!releases.join(older).exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stage_rejects_non_executable_plait_and_accepts_executable_plait() {
        let root = scratch();
        let source = root.join("source");
        fs::create_dir_all(source.join(NEW).join("bin")).unwrap();
        fs::write(
            source.join(NEW).join("component.json"),
            format!(r#"{{"component":"host","build_id":"{NEW}"}}"#),
        )
        .unwrap();
        let host = source.join(NEW).join("bin/plait-host");
        fs::write(&host, "host").unwrap();
        fs::set_permissions(&host, fs::Permissions::from_mode(0o755)).unwrap();
        let cli = source.join(NEW).join("bin/plait");
        fs::write(&cli, "cli").unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o644)).unwrap();
        let bad = root.join("bad.tar.gz");
        assert!(
            Command::new("tar")
                .arg("-czf")
                .arg(&bad)
                .arg("-C")
                .arg(&source)
                .arg(NEW)
                .status()
                .unwrap()
                .success()
        );
        assert!(stage(&root, &release(&bad), &bad).is_err());

        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        let good = root.join("good.tar.gz");
        assert!(
            Command::new("tar")
                .arg("-czf")
                .arg(&good)
                .arg("-C")
                .arg(&source)
                .arg(NEW)
                .status()
                .unwrap()
                .success()
        );
        let staged = stage(&root, &release(&good), &good).unwrap();
        assert!(staged.with_file_name("plait").is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
