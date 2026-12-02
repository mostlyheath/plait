//! Machines to suggest in the Add a machine sheet: host aliases from the
//! person's SSH configuration and the machines Tailscale lists. Both are read
//! on this computer, on a background thread, and are sent nowhere.
use crate::machines::{Machines, Transport};
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// The most suggestions the sheet draws.
pub const SHOWN: usize = 6;
/// An SSH configuration larger than this is not read.
const FILE_LIMIT: u64 = 256 * 1024;
/// The most files one read opens, the first included.
const FILES_LIMIT: usize = 16;
/// How deep `Include` may nest.
const DEPTH_LIMIT: usize = 4;
/// The most names kept from either source.
const NAMES_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    SshConfig,
    Tailscale,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// What choosing it types in the field.
    pub machine: String,
    pub source: Source,
    /// Said beside the name: where it came from and, for Tailscale, its state.
    pub detail: String,
}

/// A machine Tailscale lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub name: String,
    pub system: String,
    pub online: bool,
}

/// What was read for the sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    pub ssh_hosts: Vec<String>,
    pub peers: Vec<Peer>,
}

/// One file's `Host` names and the files it includes.
#[derive(Debug, Default, PartialEq, Eq)]
struct Parsed {
    hosts: Vec<String>,
    includes: Vec<String>,
}

/// Splits a configuration line into its keyword and arguments. The keyword
/// may be followed by spaces or `=`, and an argument may be quoted.
fn words(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(line.len());
    let keyword = line[..end].to_ascii_lowercase();
    let rest = line[end..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in rest.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    arguments.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        arguments.push(current);
    }
    Some((keyword, arguments))
}

/// A name a person could type: no pattern, no negation, and nothing SSH
/// would read as an option.
fn plain_host(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
}

fn parse_ssh_config(text: &str) -> Parsed {
    let mut parsed = Parsed::default();
    for line in text.lines() {
        let Some((keyword, arguments)) = words(line) else {
            continue;
        };
        match keyword.as_str() {
            "host" => parsed
                .hosts
                .extend(arguments.into_iter().filter(|name| plain_host(name))),
            "include" => parsed.includes.extend(arguments),
            _ => {}
        }
    }
    parsed
}

/// Whether `name` matches `pattern`, where `*` stands for any run of
/// characters and `?` for one.
fn wildcard(pattern: &str, name: &str) -> bool {
    let (pattern, name): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), name.chars().collect());
    let (mut p, mut n, mut star, mut mark) = (0, 0, None, 0);
    while n < name.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == name[n]) {
            p += 1;
            n += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            mark = n;
            p += 1;
        } else if let Some(at) = star {
            p = at + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// The files an `Include` names, among those inside `ssh_dir`. A pattern is
/// honoured in the file name only; a path that leaves the folder, by `..` or
/// by a link, names nothing.
fn included(ssh_dir: &Path, root: &Path, include: &str) -> Vec<PathBuf> {
    let path = match include.strip_prefix("~/") {
        Some(rest) => match ssh_dir.parent() {
            Some(home) => home.join(rest),
            None => return Vec::new(),
        },
        None if Path::new(include).is_absolute() => PathBuf::from(include),
        None => ssh_dir.join(include),
    };
    let (Some(folder), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return Vec::new();
    };
    let inside = |path: &Path| {
        path.canonicalize()
            .ok()
            .filter(|real| real.starts_with(root) && real.is_file())
    };
    if !name.contains(['*', '?']) {
        return inside(&path).into_iter().collect();
    }
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|file| wildcard(name, file))
        })
        .filter_map(|entry| inside(&entry.path()))
        .collect();
    files.sort();
    files
}

fn read_bounded(path: &Path) -> Option<String> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > FILE_LIMIT {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Blocking. The plain `Host` names in `ssh_dir/config` and the files it
/// includes from inside `ssh_dir`, each once: a file's own names first, then
/// those of the files it includes, in the order it includes them.
pub fn read_ssh_hosts(ssh_dir: &Path) -> Vec<String> {
    let Ok(root) = ssh_dir.canonicalize() else {
        return Vec::new();
    };
    let mut hosts = Vec::new();
    let mut seen = HashSet::new();
    let mut opened = HashSet::new();
    let mut queue = vec![(root.join("config"), 0usize)];
    while let Some((path, depth)) = queue.pop() {
        if opened.len() >= FILES_LIMIT || !opened.insert(path.clone()) {
            continue;
        }
        let Some(text) = read_bounded(&path) else {
            continue;
        };
        let parsed = parse_ssh_config(&text);
        for host in parsed.hosts {
            if hosts.len() < NAMES_LIMIT && seen.insert(host.to_lowercase()) {
                hosts.push(host);
            }
        }
        if depth < DEPTH_LIMIT {
            // Reversed, so the first include is read next.
            for include in parsed.includes.iter().rev() {
                for file in included(ssh_dir, &root, include).into_iter().rev() {
                    queue.push((file, depth + 1));
                }
            }
        }
    }
    hosts
}

#[derive(Deserialize)]
struct Status {
    #[serde(rename = "Peer", default)]
    peer: Option<std::collections::BTreeMap<String, StatusPeer>>,
}

#[derive(Deserialize)]
struct StatusPeer {
    #[serde(rename = "HostName", default)]
    host_name: String,
    #[serde(rename = "DNSName", default)]
    dns_name: String,
    #[serde(rename = "OS", default)]
    os: String,
    #[serde(rename = "Online", default)]
    online: bool,
}

/// The systems a Plait host can run on, as Tailscale names them.
fn system(os: &str) -> Option<&'static str> {
    match os.to_ascii_lowercase().as_str() {
        "linux" => Some("Linux"),
        "macos" => Some("macOS"),
        _ => None,
    }
}

/// The machines in the output of `tailscale status --json` that could run a
/// Plait host, online ones first, then by name. Each is named by the first
/// label of its tailnet name, which SSH resolves on the tailnet.
pub fn tailscale_peers(json: &str) -> Vec<Peer> {
    let Ok(status) = serde_json::from_str::<Status>(json) else {
        return Vec::new();
    };
    let mut peers: Vec<Peer> = status
        .peer
        .unwrap_or_default()
        .into_values()
        .filter_map(|peer| {
            let system = system(&peer.os)?;
            let label = peer.dns_name.split('.').next().unwrap_or_default();
            let name = if plain_host(label) {
                label
            } else {
                peer.host_name.as_str()
            };
            plain_host(name).then(|| Peer {
                name: name.to_owned(),
                system: system.to_owned(),
                online: peer.online,
            })
        })
        .collect();
    peers.sort_by(|a, b| {
        b.online
            .cmp(&a.online)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    peers.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    peers.truncate(NAMES_LIMIT);
    peers
}

/// Where the Tailscale command line may be: the app's own copy first.
#[cfg(feature = "local-host")]
const TAILSCALE: [&str; 4] = [
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    "/opt/homebrew/bin/tailscale",
    "/usr/local/bin/tailscale",
    "/usr/bin/tailscale",
];
/// How long Tailscale may take to answer before it is not asked again.
#[cfg(feature = "local-host")]
const TAILSCALE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// The most output read from it.
#[cfg(feature = "local-host")]
const OUTPUT_LIMIT: u64 = 4 * 1024 * 1024;

/// Blocking, for at most `wait`. What `program` printed, if it ended well in
/// time; it is stopped if it did not.
#[cfg(feature = "local-host")]
fn run_bounded(program: &Path, arguments: &[&str], wait: std::time::Duration) -> Option<String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    let mut child = Command::new(program)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        stdout
            .take(OUTPUT_LIMIT)
            .read_to_string(&mut text)
            .ok()
            .map(|_| text)
    });
    let deadline = std::time::Instant::now() + wait;
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let text = reader.join().ok().flatten();
    ended.then_some(text).flatten()
}

/// Blocking, for at most a few seconds. The machines the Tailscale app on
/// this computer lists; none when it is not installed or does not answer.
#[cfg(feature = "local-host")]
pub fn read_tailscale_peers() -> Vec<Peer> {
    TAILSCALE
        .iter()
        .map(Path::new)
        .find(|program| program.is_file())
        .and_then(|program| run_bounded(program, &["status", "--json"], TAILSCALE_WAIT))
        .map(|json| tailscale_peers(&json))
        .unwrap_or_default()
}

/// Blocking. Everything the sheet may suggest, read on this computer.
#[cfg(feature = "local-host")]
pub fn read() -> Known {
    let ssh_hosts = std::env::var_os("HOME")
        .map(|home| read_ssh_hosts(&PathBuf::from(home).join(".ssh")))
        .unwrap_or_default();
    Known {
        ssh_hosts,
        peers: read_tailscale_peers(),
    }
}

/// The host part of a saved machine, to leave it out of the suggestions.
fn saved_host(transport: &Transport) -> Option<String> {
    match transport {
        Transport::Local => None,
        Transport::Ssh { destination, .. } => destination
            .as_str()
            .rsplit('@')
            .next()
            .map(str::to_lowercase),
        Transport::Tailnet { host, .. } => Some(host.to_lowercase()),
    }
}

/// What to offer under the field for what is typed so far: SSH aliases
/// first, then Tailscale machines, leaving out saved machines and what is
/// already typed in full. Nothing typed offers the first few of each.
pub fn suggest(known: &Known, saved: &Machines, typed: &str) -> Vec<Suggestion> {
    let typed = typed.trim().to_lowercase();
    // A user typed before `@` stays; the host after it is what is matched.
    let (user, wanted) = match typed.rsplit_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, typed.as_str()),
    };
    let taken: HashSet<String> = saved
        .list()
        .iter()
        .filter_map(|machine| saved_host(&machine.transport))
        .collect();
    let mut seen = HashSet::new();
    let mut offer = |name: &str, source: Source, detail: String| {
        let key = name.to_lowercase();
        let fits = key != wanted && key.contains(wanted) && !taken.contains(&key);
        (fits && seen.insert(key)).then(|| Suggestion {
            machine: match user {
                Some(user) => format!("{user}@{name}"),
                None => name.to_owned(),
            },
            source,
            detail,
        })
    };
    let ssh: Vec<Suggestion> = known
        .ssh_hosts
        .iter()
        .filter_map(|host| offer(host, Source::SshConfig, "SSH config".into()))
        .collect();
    let peers: Vec<Suggestion> = known
        .peers
        .iter()
        .filter_map(|peer| {
            let state = if peer.online { "online" } else { "offline" };
            offer(
                &peer.name,
                Source::Tailscale,
                format!("Tailscale · {} · {state}", peer.system),
            )
        })
        .collect();
    // Names that start with what is typed come before names that hold it.
    let mut all: Vec<Suggestion> = ssh.into_iter().chain(peers).collect();
    all.sort_by_key(|suggestion| {
        let name = suggestion
            .machine
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        !name.starts_with(wanted)
    });
    all.truncate(SHOWN);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::ssh::SshDestination;

    #[test]
    fn host_names_are_read_and_patterns_are_left_out() {
        let parsed = parse_ssh_config(
            "# Work\nHost build build-2  *.internal !bastion web?\n  HostName 10.0.0.4\n  User you\n\nhost=\"quoted\"\nHOST\tTabbed\nMatch host example\nInclude config.d/* ~/.ssh/extra\nHost -oProxyCommand=x bad/slash\n",
        );
        assert_eq!(parsed.hosts, ["build", "build-2", "quoted", "Tabbed"]);
        assert_eq!(parsed.includes, ["config.d/*", "~/.ssh/extra"]);
        assert_eq!(parse_ssh_config(""), Parsed::default());
    }

    #[test]
    fn a_pattern_matches_whole_file_names() {
        for (pattern, name, matches) in [
            ("*", "anything", true),
            ("*.conf", "work.conf", true),
            ("*.conf", "work.conf.bak", false),
            ("work-?", "work-1", true),
            ("work-?", "work-12", false),
            ("a*b*c", "aXbYc", true),
            ("a*b*c", "aXbY", false),
            ("", "", true),
            ("", "x", false),
        ] {
            assert_eq!(wildcard(pattern, name), matches, "{pattern} {name}");
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("plait-suggest-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home/.ssh/config.d")).unwrap();
        dir
    }

    #[test]
    fn includes_are_followed_only_inside_the_ssh_folder() {
        let dir = scratch("include");
        let ssh = dir.join("home/.ssh");
        std::fs::write(dir.join("outside"), "Host outside\n").unwrap();
        std::fs::write(dir.join("home/elsewhere"), "Host elsewhere\n").unwrap();
        std::fs::write(
            ssh.join("config"),
            format!(
                "Include config.d/*.conf ~/.ssh/extra ../elsewhere ~/elsewhere {} link missing\nHost first\nHost first FIRST\n",
                dir.join("outside").display()
            ),
        )
        .unwrap();
        std::fs::write(ssh.join("config.d/b.conf"), "Host b\nInclude ../config\n").unwrap();
        std::fs::write(ssh.join("config.d/a.conf"), "Host a\n").unwrap();
        std::fs::write(ssh.join("config.d/skipped.txt"), "Host skipped\n").unwrap();
        std::fs::write(ssh.join("extra"), "Host extra\n").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("outside"), ssh.join("link")).unwrap();
        // A file's own names, then its includes in order; a file is read once.
        assert_eq!(read_ssh_hosts(&ssh), ["first", "a", "b", "extra"]);
        assert!(read_ssh_hosts(&dir.join("no-such-folder")).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reading_is_bounded() {
        let dir = scratch("bounds");
        let ssh = dir.join("home/.ssh");
        // A chain of includes stops at the depth limit.
        for depth in 0..8 {
            let name = if depth == 0 {
                "config".to_owned()
            } else {
                format!("level-{depth}")
            };
            std::fs::write(
                ssh.join(name),
                format!("Host depth-{depth}\nInclude level-{}\n", depth + 1),
            )
            .unwrap();
        }
        assert_eq!(read_ssh_hosts(&ssh).len(), DEPTH_LIMIT + 1);
        // A file too large to be a configuration is not read.
        let mut big = "Host big\n".to_owned();
        big.push_str(&"# padding\n".repeat(FILE_LIMIT as usize / 10 + 1));
        std::fs::write(ssh.join("config"), big).unwrap();
        assert!(read_ssh_hosts(&ssh).is_empty());
        // More names than the limit are cut off.
        let many: String = (0..NAMES_LIMIT + 20)
            .map(|n| format!("Host h{n}\n"))
            .collect();
        std::fs::write(ssh.join("config"), many).unwrap();
        assert_eq!(read_ssh_hosts(&ssh).len(), NAMES_LIMIT);
        std::fs::remove_dir_all(dir).unwrap();
    }

    const STATUS: &str = r#"{
        "Version": "1.80.0",
        "Self": {"HostName": "laptop", "DNSName": "laptop.tail0000.ts.net.", "OS": "macOS", "Online": true},
        "Peer": {
            "nodekey:1": {"HostName": "Build Box", "DNSName": "build.tail0000.ts.net.", "OS": "linux", "Online": false},
            "nodekey:2": {"HostName": "phone", "DNSName": "phone.tail0000.ts.net.", "OS": "iOS", "Online": true},
            "nodekey:3": {"HostName": "studio", "DNSName": "studio.tail0000.ts.net.", "OS": "macOS", "Online": true},
            "nodekey:4": {"HostName": "pc", "DNSName": "pc.tail0000.ts.net.", "OS": "windows", "Online": true},
            "nodekey:5": {"HostName": "shared", "DNSName": "", "OS": "linux", "Online": true},
            "nodekey:6": {"HostName": "bad name", "DNSName": "", "OS": "linux", "Online": true}
        }
    }"#;

    #[test]
    fn tailscale_machines_that_could_run_a_host_are_listed_online_first() {
        assert_eq!(
            tailscale_peers(STATUS),
            [
                Peer {
                    name: "shared".into(),
                    system: "Linux".into(),
                    online: true
                },
                Peer {
                    name: "studio".into(),
                    system: "macOS".into(),
                    online: true
                },
                Peer {
                    name: "build".into(),
                    system: "Linux".into(),
                    online: false
                },
            ]
        );
        assert!(tailscale_peers("not json").is_empty());
        assert!(tailscale_peers(r#"{"Peer": null}"#).is_empty());
        assert!(tailscale_peers("{}").is_empty());
    }

    #[cfg(all(unix, feature = "local-host"))]
    #[test]
    fn a_command_that_does_not_answer_is_stopped() {
        use std::time::{Duration, Instant};
        let sh = Path::new("/bin/sh");
        assert_eq!(
            run_bounded(sh, &["-c", "echo '{}'"], Duration::from_secs(5)).as_deref(),
            Some("{}\n")
        );
        assert_eq!(
            run_bounded(sh, &["-c", "echo no; exit 3"], Duration::from_secs(5)),
            None
        );
        let started = Instant::now();
        assert_eq!(
            run_bounded(sh, &["-c", "exec sleep 30"], Duration::from_millis(100)),
            None
        );
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(
            run_bounded(Path::new("/no/such/program"), &[], Duration::from_secs(1)),
            None
        );
    }

    /// Run by hand on a computer with Tailscale: `cargo test -p plait-client
    /// this_computers_tailscale -- --ignored --nocapture`. It prints counts,
    /// not names.
    #[cfg(feature = "local-host")]
    #[test]
    #[ignore = "reads this computer's Tailscale and SSH configuration"]
    fn this_computers_tailscale_and_ssh_configuration_are_read() {
        let known = read();
        let online = known.peers.iter().filter(|peer| peer.online).count();
        println!(
            "{} SSH names, {} Tailscale machines ({online} online)",
            known.ssh_hosts.len(),
            known.peers.len()
        );
        assert!(known.peers.iter().all(|peer| plain_host(&peer.name)));
    }

    #[test]
    fn suggestions_follow_what_is_typed_and_leave_out_saved_machines() {
        let known = Known {
            ssh_hosts: vec!["build".into(), "web-build".into(), "staging".into()],
            peers: tailscale_peers(STATUS),
        };
        let mut saved = Machines::default();
        let names = |typed: &str, saved: &Machines| -> Vec<String> {
            suggest(&known, saved, typed)
                .into_iter()
                .map(|s| s.machine)
                .collect()
        };
        // Nothing typed: SSH aliases, then Tailscale machines not already named.
        assert_eq!(
            names("", &saved),
            ["build", "web-build", "staging", "shared", "studio"]
        );
        let all = suggest(&known, &saved, "");
        assert_eq!(all[0].detail, "SSH config");
        assert_eq!(all[3].detail, "Tailscale · Linux · online");
        assert_eq!(all[3].source, Source::Tailscale);

        // A name that starts with what is typed comes first.
        assert_eq!(names("BU", &saved), ["build", "web-build"]);
        assert_eq!(names("s", &saved), ["staging", "shared", "studio"]);
        // A user typed first is kept; a name typed in full is not offered.
        assert_eq!(names("you@st", &saved), ["you@staging", "you@studio"]);
        assert_eq!(names("build", &saved), ["web-build"]);
        assert!(names("nothing-like-it", &saved).is_empty());

        saved
            .add(
                "Build",
                Transport::Ssh {
                    destination: SshDestination::new("you@build").unwrap(),
                    port: None,
                    store: None,
                },
            )
            .unwrap();
        saved
            .add(
                "Studio",
                Transport::Tailnet {
                    host: "studio".into(),
                    port: 7419,
                },
            )
            .unwrap();
        assert_eq!(names("", &saved), ["web-build", "staging", "shared"]);

        let many = Known {
            ssh_hosts: (0..20).map(|n| format!("host-{n}")).collect(),
            peers: Vec::new(),
        };
        assert_eq!(suggest(&many, &Machines::default(), "").len(), SHOWN);
    }
}
