//! Adding a machine: what was typed, the checks that run before anything is
//! saved, and the words for each. Nothing here touches the network or disk;
//! the desktop runs each check in the background and reports its result.
use crate::{
    machine,
    machines::{MachineId, Machines, Transport},
    remote::{install::Probe, ssh::SshDestination},
};
use std::path::PathBuf;

/// The port `plait-host serve --tailnet` listens on unless told otherwise.
pub const TAILNET_PORT: u16 = 7419;

/// How this Mac reaches the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Via {
    /// Over the person's own SSH. Plait can install and update its host this way.
    #[default]
    Ssh,
    /// Straight to a host that serves the tailnet.
    Tailnet,
}

/// The sheet's fields, as typed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typed {
    pub machine: String,
    pub via: Via,
    pub ssh_port: String,
    pub store: String,
    pub tailnet_port: String,
}

const PORT_ERROR: &str = "The port is a number from 1 to 65535.";

fn port(text: &str) -> Result<Option<u16>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
        .map(Some)
        .ok_or_else(|| PORT_ERROR.to_owned())
}

/// The transport the typed fields describe, or what is wrong with them.
pub fn transport(typed: &Typed) -> Result<Transport, String> {
    let machine = typed.machine.trim();
    if machine.is_empty() {
        return Err("Type the machine's name, user@host, or an SSH alias.".into());
    }
    let transport = match typed.via {
        Via::Tailnet => {
            if machine.contains('@') {
                return Err("A direct Tailscale connection takes the machine's name or address, without a user.".into());
            }
            Transport::Tailnet {
                host: machine.to_owned(),
                port: port(&typed.tailnet_port)?.unwrap_or(TAILNET_PORT),
            }
        }
        Via::Ssh => {
            let destination = SshDestination::new(machine).map_err(|_| {
                "That is not a name SSH accepts. Use a host name, user@host, or an alias from your SSH config.".to_owned()
            })?;
            let store = typed.store.trim();
            let store = if store.is_empty() {
                None
            } else {
                let path = PathBuf::from(store);
                if !path.is_absolute() {
                    return Err("The store is an absolute path on that machine.".into());
                }
                Some(path)
            };
            Transport::Ssh {
                destination,
                port: port(&typed.ssh_port)?,
                store,
            }
        }
    };
    transport.validate()?;
    Ok(transport)
}

/// The fields that describe a saved transport, to change it.
pub fn typed(transport: &Transport) -> Typed {
    match transport {
        Transport::Local => Typed::default(),
        Transport::Ssh {
            destination,
            port,
            store,
        } => Typed {
            machine: destination.as_str().to_owned(),
            via: Via::Ssh,
            ssh_port: port.map(|port| port.to_string()).unwrap_or_default(),
            store: store
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            tailnet_port: String::new(),
        },
        Transport::Tailnet { host, port } => Typed {
            machine: host.clone(),
            via: Via::Tailnet,
            // The usual port is left for the placeholder to show.
            tailnet_port: if *port == TAILNET_PORT {
                String::new()
            } else {
                port.to_string()
            },
            ..Typed::default()
        },
    }
}

/// The host part of what was typed: `you@build.example.com` is `build`.
fn host_label(transport: &Transport) -> String {
    let raw = match transport {
        Transport::Local => return machine::FALLBACK_NAME.into(),
        Transport::Ssh { destination, .. } => destination
            .as_str()
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .to_owned(),
        Transport::Tailnet { host, .. } => host.clone(),
    };
    let bare = raw.trim_matches(['[', ']']);
    // An address has no first label to keep.
    if bare.parse::<std::net::IpAddr>().is_ok() {
        return bare.to_owned();
    }
    machine::display_name(bare)
}

/// What the person typed, for the check lines.
fn target(transport: &Transport) -> String {
    match transport {
        Transport::Local => machine::FALLBACK_NAME.into(),
        Transport::Ssh { destination, .. } => destination.as_str().to_owned(),
        Transport::Tailnet { host, port } => format!("{host}:{port}"),
    }
}

/// `name`, or `name 2`, `name 3`… when a saved machine already has it.
pub fn free_name(name: &str, saved: &Machines) -> String {
    let taken = |candidate: &str| {
        saved
            .list()
            .iter()
            .any(|machine| machine.name.to_lowercase() == candidate.to_lowercase())
    };
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| name.to_owned())
}

/// The checks, in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Reach,
    Host,
    Connect,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    #[default]
    Waiting,
    Running,
    Passed,
    /// The machine answered and has no Plait host. `blocker` says why one
    /// cannot be installed from here, when it cannot.
    Missing {
        blocker: Option<String>,
    },
    Installing,
    Failed {
        reason: String,
        advice: Option<String>,
    },
}

/// One check as the sheet draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub check: Check,
    pub state: CheckState,
    pub words: String,
    /// What to try, or what an install does. Drawn under the words.
    pub note: Option<String>,
}

/// What the machine said when it was reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reached {
    Ssh(Probe),
    Tailnet,
}

/// What the desktop does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// The reply was for an older attempt, or nothing follows.
    Nothing,
    /// Open the link and ask the host for its status.
    Connect(Transport),
}

/// Why a machine without a host cannot get one from here, if it cannot.
pub fn install_blocker(probe: &Probe) -> Option<String> {
    if probe.platform.is_none() {
        return Some(format!(
            "Plait has no host for {} yet; hosts are published for Linux on x86_64 and arm64.",
            if probe.system.is_empty() {
                "this system"
            } else {
                &probe.system
            }
        ));
    }
    (!probe.downloader).then(|| "That machine needs curl or wget to download Plait.".to_owned())
}

pub const INSTALL_NOTE: &str = "Downloads the newest Plait host on that machine, checks it against the signed release, and starts it, as you, without administrator rights.";

/// Says which refusal SSH met, and what to try.
pub fn reach_failure(error: &str, target: &str) -> (String, String) {
    let has = |needles: &[&str]| {
        let lower = error.to_lowercase();
        needles.iter().any(|needle| lower.contains(needle))
    };
    if has(&["permission denied", "too many authentication failures"]) {
        return (
            format!("{target} refused your SSH key."),
            format!(
                "Plait uses your own keys and never asks for a password. Try ssh {target} in Terminal: it must connect without asking for one."
            ),
        );
    }
    if has(&["host key verification failed"]) {
        return (
            format!("This Mac has not accepted {target}'s host key."),
            format!("Run ssh {target} in Terminal once, accept its key, then retry."),
        );
    }
    if has(&[
        "could not resolve hostname",
        "name or service not known",
        "nodename nor servname",
    ]) {
        return (
            format!("No machine answers to the name {target}."),
            "Check the spelling, or use its address. An alias comes from your SSH config.".into(),
        );
    }
    if has(&[
        "timed out",
        "connection refused",
        "no route to host",
        "network is unreachable",
        "connection closed",
        "connection reset",
    ]) {
        return (
            format!("{target} did not answer."),
            "Check that it is on, that this Mac can reach it, and that it accepts SSH on this port.".into(),
        );
    }
    (
        format!("SSH could not reach {target}. {}", error.trim()),
        format!("Try ssh {target} in Terminal to see what it says."),
    )
}

/// The machine is ready to save: every check passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub transport: Transport,
    /// The name the machine gives itself, made free among the saved ones.
    pub name: String,
    /// Said after an install: whether the host keeps running after log-out.
    pub installed_note: Option<String>,
}

/// The checks of one attempt to add a machine. A newer attempt, or closing
/// the sheet, makes every reply to an older one a no-op.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    epoch: u64,
    transport: Option<Transport>,
    reach: CheckState,
    host: CheckState,
    connect: CheckState,
    probe: Option<Probe>,
    linger: Option<bool>,
    name: Option<String>,
}

impl Flow {
    /// Starts the checks for what was typed. Nothing is saved. `editing` is
    /// the saved machine whose connection is being changed, which may keep
    /// the one it has.
    pub fn begin(
        &mut self,
        typed: &Typed,
        saved: &Machines,
        editing: Option<&MachineId>,
    ) -> Result<(u64, Transport), String> {
        let transport = transport(typed)?;
        if let Some(machine) = saved
            .list()
            .iter()
            .find(|machine| machine.transport == transport && Some(&machine.id) != editing)
        {
            return Err(format!("{} is already saved.", machine.name));
        }
        self.epoch += 1;
        *self = Self {
            epoch: self.epoch,
            transport: Some(transport.clone()),
            reach: CheckState::Running,
            ..Self::default()
        };
        Ok((self.epoch, transport))
    }

    /// Forgets the attempt; a reply still on its way is dropped.
    pub fn cancel(&mut self) {
        *self = Self {
            epoch: self.epoch + 1,
            ..Self::default()
        };
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn started(&self) -> bool {
        self.transport.is_some()
    }

    /// The machine being checked, as it was typed.
    pub fn target(&self) -> Option<String> {
        self.transport.as_ref().map(target)
    }

    /// How the machine being checked is reached.
    pub fn transport(&self) -> Option<&Transport> {
        self.transport.as_ref()
    }

    /// A check or an install is under way.
    pub fn busy(&self) -> bool {
        [&self.reach, &self.host, &self.connect]
            .into_iter()
            .any(|state| matches!(state, CheckState::Running | CheckState::Installing))
    }

    pub fn failed(&self) -> bool {
        [&self.reach, &self.host, &self.connect]
            .into_iter()
            .any(|state| matches!(state, CheckState::Failed { .. }))
    }

    /// An install can be started: the host is missing and nothing blocks it.
    pub fn can_install(&self) -> bool {
        matches!(self.host, CheckState::Missing { blocker: None })
            || (self.probe.is_some()
                && matches!(self.host, CheckState::Failed { .. })
                && self.reach == CheckState::Passed)
    }

    /// The platform a host archive is fetched for, while an install is possible.
    pub fn install_platform(&self) -> Option<&str> {
        self.can_install()
            .then(|| self.probe.as_ref()?.platform.as_deref())
            .flatten()
    }

    fn current(&self, epoch: u64) -> Option<Transport> {
        (epoch == self.epoch)
            .then(|| self.transport.clone())
            .flatten()
    }

    fn with_ssh(&self) -> bool {
        matches!(self.transport, Some(Transport::Ssh { .. }))
    }

    pub fn reached(&mut self, epoch: u64, result: Result<Reached, String>) -> Next {
        let Some(transport) = self.current(epoch) else {
            return Next::Nothing;
        };
        if self.reach != CheckState::Running {
            return Next::Nothing;
        }
        match result {
            Err(error) => {
                let target = target(&transport);
                let (reason, advice) = if self.with_ssh() {
                    reach_failure(&error, &target)
                } else {
                    (
                        format!("{target} did not answer over Tailscale."),
                        "On that machine, run plait-host tailnet allow --me and plait-host serve --tailnet. Or connect over SSH, which can also install Plait there.".into(),
                    )
                };
                self.reach = CheckState::Failed {
                    reason,
                    advice: Some(advice),
                };
                Next::Nothing
            }
            Ok(Reached::Tailnet) => {
                self.reach = CheckState::Passed;
                self.connect = CheckState::Running;
                Next::Connect(transport)
            }
            Ok(Reached::Ssh(probe)) => {
                self.reach = CheckState::Passed;
                let installed = probe.installed;
                let blocker = install_blocker(&probe);
                self.probe = Some(probe);
                if installed {
                    self.host = CheckState::Passed;
                    self.connect = CheckState::Running;
                    Next::Connect(transport)
                } else {
                    self.host = CheckState::Missing { blocker };
                    Next::Nothing
                }
            }
        }
    }

    /// The person chose to install. Returns whether the install may start.
    pub fn install_started(&mut self) -> bool {
        if !self.can_install() || self.install_platform().is_none() {
            return false;
        }
        self.host = CheckState::Installing;
        true
    }

    /// `result` is whether the host keeps running after log-out, or why the
    /// install failed.
    pub fn installed(&mut self, epoch: u64, result: Result<bool, String>) -> Next {
        let Some(transport) = self.current(epoch) else {
            return Next::Nothing;
        };
        if self.host != CheckState::Installing {
            return Next::Nothing;
        }
        match result {
            Ok(linger) => {
                self.linger = Some(linger);
                self.host = CheckState::Passed;
                self.connect = CheckState::Running;
                Next::Connect(transport)
            }
            Err(error) => {
                self.host = CheckState::Failed {
                    reason: format!("Plait was not installed. {}", error.trim()),
                    advice: None,
                };
                Next::Nothing
            }
        }
    }

    pub fn connected(&mut self, epoch: u64, result: Result<(), String>, saved: &Machines) {
        let Some(transport) = self.current(epoch) else {
            return;
        };
        if self.connect != CheckState::Running {
            return;
        }
        match result {
            Ok(()) => {
                self.connect = CheckState::Passed;
                let reported = self
                    .probe
                    .as_ref()
                    .map(|probe| probe.name.trim())
                    .filter(|name| !name.is_empty())
                    .map(machine::display_name)
                    .unwrap_or_else(|| host_label(&transport));
                self.name = Some(free_name(&reported, saved));
            }
            Err(error) => {
                let advice = if self.with_ssh() {
                    "The machine answers and has Plait, but its host did not. Retry; if it keeps failing, update Plait there."
                } else {
                    "The port answers, but not as a Plait host this app can use. Check the port, and that Plait is up to date there."
                };
                self.connect = CheckState::Failed {
                    reason: format!("Could not connect to Plait's host. {}", error.trim()),
                    advice: Some(advice.into()),
                };
            }
        }
    }

    pub fn ready(&self) -> Option<Ready> {
        if self.connect != CheckState::Passed {
            return None;
        }
        let transport = self.transport.clone()?;
        let name = self.name.clone()?;
        let installed_note = self.linger.filter(|linger| !linger).map(|_| {
            format!(
                "Plait's host stops when you log out of {name} unless an administrator runs loginctl enable-linger for your account there."
            )
        });
        Some(Ready {
            transport,
            name,
            installed_note,
        })
    }

    /// The checks as the sheet draws them: three over SSH, two over Tailscale.
    pub fn lines(&self) -> Vec<Line> {
        let Some(transport) = &self.transport else {
            return Vec::new();
        };
        let target = target(transport);
        let ssh = self.with_ssh();
        let mut lines = vec![self.reach_line(&target, ssh)];
        if ssh {
            lines.push(self.host_line(&target));
        }
        lines.push(self.connect_line());
        lines
    }

    fn reach_line(&self, target: &str, ssh: bool) -> Line {
        let over = if ssh { "SSH" } else { "Tailscale" };
        let (words, note) = match &self.reach {
            CheckState::Failed { reason, advice } => (reason.clone(), advice.clone()),
            CheckState::Passed => {
                let system = self
                    .probe
                    .as_ref()
                    .map(|probe| probe.system.trim())
                    .filter(|system| !system.is_empty());
                (
                    match system {
                        Some(system) => format!("{target} answers over {over} · {system}"),
                        None => format!("{target} answers over {over}"),
                    },
                    None,
                )
            }
            CheckState::Running => (format!("Reaching {target} over {over}…"), None),
            _ => (format!("Reach it over {over}"), None),
        };
        Line {
            check: Check::Reach,
            state: self.reach.clone(),
            words,
            note,
        }
    }

    fn host_line(&self, target: &str) -> Line {
        let (words, note) = match &self.host {
            CheckState::Failed { reason, advice } => (reason.clone(), advice.clone()),
            CheckState::Passed if self.linger.is_some() => {
                ("Plait's host is installed and started".to_owned(), None)
            }
            CheckState::Passed => ("Plait's host is there".to_owned(), None),
            CheckState::Missing { blocker } => (
                format!("Plait is not installed on {target}."),
                Some(blocker.clone().unwrap_or_else(|| INSTALL_NOTE.to_owned())),
            ),
            CheckState::Installing => (
                format!("Installing Plait on {target}…"),
                Some("The machine downloads the release, checks it, and starts its host.".into()),
            ),
            CheckState::Running => ("Looking for Plait's host…".to_owned(), None),
            CheckState::Waiting => ("Look for Plait's host".to_owned(), None),
        };
        Line {
            check: Check::Host,
            state: self.host.clone(),
            words,
            note,
        }
    }

    fn connect_line(&self) -> Line {
        let (words, note) = match &self.connect {
            CheckState::Failed { reason, advice } => (reason.clone(), advice.clone()),
            CheckState::Passed => ("Connected to Plait's host".to_owned(), None),
            CheckState::Running => ("Connecting to Plait's host…".to_owned(), None),
            _ => ("Connect".to_owned(), None),
        };
        Line {
            check: Check::Connect,
            state: self.connect.clone(),
            words,
            note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(machine: &str) -> Typed {
        Typed {
            machine: machine.into(),
            ..Typed::default()
        }
    }

    fn probe(installed: bool) -> Probe {
        Probe {
            platform: Some("linux-x86_64".into()),
            system: "Linux x86_64".into(),
            installed,
            downloader: true,
            name: "build.example.net".into(),
        }
    }

    fn states(flow: &Flow) -> Vec<CheckState> {
        flow.lines().into_iter().map(|line| line.state).collect()
    }

    #[test]
    fn typed_fields_become_a_transport_or_say_what_is_wrong() {
        assert_eq!(
            transport(&Typed {
                machine: " you@build ".into(),
                ssh_port: "2222".into(),
                store: "/srv/plait".into(),
                ..Typed::default()
            }),
            Ok(Transport::Ssh {
                destination: SshDestination::new("you@build").unwrap(),
                port: Some(2222),
                store: Some("/srv/plait".into()),
            })
        );
        assert_eq!(
            transport(&Typed {
                machine: "build".into(),
                via: Via::Tailnet,
                ..Typed::default()
            }),
            Ok(Transport::Tailnet {
                host: "build".into(),
                port: TAILNET_PORT,
            })
        );
        assert!(
            transport(&typed("  "))
                .unwrap_err()
                .starts_with("Type the machine")
        );
        assert!(
            transport(&typed("-oProxyCommand=x"))
                .unwrap_err()
                .contains("SSH accepts")
        );
        assert!(transport(&typed("two words")).is_err());
        for bad in ["0", "70000", "ssh"] {
            let mut fields = typed("build");
            fields.ssh_port = bad.into();
            assert_eq!(transport(&fields), Err(PORT_ERROR.into()), "{bad}");
        }
        let mut fields = typed("build");
        fields.store = "plait".into();
        assert!(transport(&fields).unwrap_err().contains("absolute path"));
        let mut fields = typed("you@build");
        fields.via = Via::Tailnet;
        assert!(transport(&fields).unwrap_err().contains("without a user"));
    }

    #[test]
    fn a_machine_with_plait_passes_each_check_and_is_named_by_itself() {
        let saved = Machines::default();
        let mut flow = Flow::default();
        assert!(flow.lines().is_empty());
        let (epoch, transport) = flow.begin(&typed("you@build"), &saved, None).unwrap();
        assert!(flow.busy());
        assert_eq!(
            states(&flow),
            [
                CheckState::Running,
                CheckState::Waiting,
                CheckState::Waiting
            ]
        );
        assert_eq!(flow.lines()[0].words, "Reaching you@build over SSH…");

        assert_eq!(
            flow.reached(epoch, Ok(Reached::Ssh(probe(true)))),
            Next::Connect(transport.clone())
        );
        assert_eq!(
            states(&flow),
            [CheckState::Passed, CheckState::Passed, CheckState::Running]
        );
        assert_eq!(
            flow.lines()[0].words,
            "you@build answers over SSH · Linux x86_64"
        );
        assert_eq!(flow.ready(), None);

        flow.connected(epoch, Ok(()), &saved);
        assert!(!flow.busy());
        assert_eq!(
            flow.ready(),
            Some(Ready {
                transport,
                name: "build".into(),
                installed_note: None,
            })
        );
    }

    #[test]
    fn a_machine_without_plait_offers_an_install_then_connects() {
        let saved = Machines::default();
        let mut flow = Flow::default();
        let (epoch, transport) = flow.begin(&typed("build"), &saved, None).unwrap();
        assert_eq!(
            flow.reached(epoch, Ok(Reached::Ssh(probe(false)))),
            Next::Nothing
        );
        let host = &flow.lines()[1];
        assert_eq!(host.state, CheckState::Missing { blocker: None });
        assert_eq!(host.words, "Plait is not installed on build.");
        assert_eq!(host.note.as_deref(), Some(INSTALL_NOTE));
        assert!(!flow.busy());
        assert_eq!(flow.install_platform(), Some("linux-x86_64"));

        assert!(flow.install_started());
        assert!(flow.busy());
        assert!(!flow.install_started(), "one install at a time");
        assert_eq!(
            flow.installed(epoch, Err("The download did not match.".into())),
            Next::Nothing
        );
        assert!(flow.failed());
        assert_eq!(
            flow.lines()[1].words,
            "Plait was not installed. The download did not match."
        );

        // Trying the install again is allowed after it failed.
        assert!(flow.install_started());
        assert_eq!(flow.installed(epoch, Ok(false)), Next::Connect(transport));
        assert_eq!(
            flow.lines()[1].words,
            "Plait's host is installed and started"
        );
        flow.connected(epoch, Ok(()), &saved);
        let ready = flow.ready().unwrap();
        assert!(
            ready
                .installed_note
                .unwrap()
                .contains("loginctl enable-linger")
        );
    }

    #[test]
    fn a_machine_that_cannot_run_a_host_says_why_and_offers_no_install() {
        let mut flow = Flow::default();
        let (epoch, _) = flow
            .begin(&typed("mini"), &Machines::default(), None)
            .unwrap();
        flow.reached(
            epoch,
            Ok(Reached::Ssh(Probe {
                platform: None,
                system: "Darwin arm64".into(),
                installed: false,
                downloader: true,
                name: "mini".into(),
            })),
        );
        let host = &flow.lines()[1];
        assert!(
            host.note
                .as_ref()
                .unwrap()
                .contains("no host for Darwin arm64")
        );
        assert!(!flow.can_install());
        assert!(!flow.install_started());
    }

    #[test]
    fn an_install_is_offered_only_where_a_host_can_run() {
        let probe = |system: &str, downloader: bool| Probe {
            platform: system
                .starts_with("Linux")
                .then(|| "linux-x86_64".to_owned()),
            system: system.into(),
            installed: false,
            downloader,
            name: String::new(),
        };
        assert_eq!(install_blocker(&probe("Linux x86_64", true)), None);
        assert!(
            install_blocker(&probe("Darwin arm64", true))
                .unwrap()
                .contains("Darwin arm64")
        );
        assert!(
            install_blocker(&probe("Linux aarch64", false))
                .unwrap()
                .contains("curl or wget")
        );
    }

    #[test]
    fn a_refusal_says_which_and_what_to_try() {
        for (error, reason, advice) in [
            (
                "you@build: Permission denied (publickey).",
                "build refused your SSH key.",
                "never asks for a password",
            ),
            (
                "ssh: Could not resolve hostname build: nodename nor servname provided, or not known",
                "No machine answers to the name build.",
                "Check the spelling",
            ),
            (
                "ssh: connect to host build port 22: Operation timed out",
                "build did not answer.",
                "Check that it is on",
            ),
            (
                "ssh: connect to host build port 22: Connection refused",
                "build did not answer.",
                "accepts SSH on this port",
            ),
            (
                "Host key verification failed.",
                "This Mac has not accepted build's host key.",
                "accept its key",
            ),
            (
                "exec request failed",
                "SSH could not reach build. exec request failed",
                "in Terminal to see",
            ),
        ] {
            let mut flow = Flow::default();
            let (epoch, _) = flow
                .begin(&typed("build"), &Machines::default(), None)
                .unwrap();
            assert_eq!(flow.reached(epoch, Err(error.into())), Next::Nothing);
            let line = &flow.lines()[0];
            assert_eq!(line.words, reason, "{error}");
            assert!(line.note.as_ref().unwrap().contains(advice), "{error}");
            assert!(flow.failed() && !flow.busy());
        }
    }

    #[test]
    fn a_direct_tailscale_machine_has_two_checks() {
        let saved = Machines::default();
        let mut flow = Flow::default();
        let fields = Typed {
            machine: "build.tailnet.ts.net".into(),
            via: Via::Tailnet,
            ..Typed::default()
        };
        let (epoch, transport) = flow.begin(&fields, &saved, None).unwrap();
        assert_eq!(states(&flow), [CheckState::Running, CheckState::Waiting]);
        assert_eq!(
            flow.lines()[0].words,
            "Reaching build.tailnet.ts.net:7419 over Tailscale…"
        );
        assert_eq!(
            flow.reached(epoch, Ok(Reached::Tailnet)),
            Next::Connect(transport)
        );
        flow.connected(epoch, Ok(()), &saved);
        assert_eq!(flow.ready().unwrap().name, "build");

        let (epoch, _) = flow.begin(&fields, &saved, None).unwrap();
        flow.reached(epoch, Err("Could not connect to tailnet host.".into()));
        let line = &flow.lines()[0];
        assert_eq!(
            line.words,
            "build.tailnet.ts.net:7419 did not answer over Tailscale."
        );
        assert!(
            line.note
                .as_ref()
                .unwrap()
                .contains("plait-host serve --tailnet")
        );
    }

    #[test]
    fn replies_to_an_older_attempt_change_nothing() {
        let saved = Machines::default();
        let mut flow = Flow::default();
        let (old, _) = flow.begin(&typed("build"), &saved, None).unwrap();
        let (new, _) = flow.begin(&typed("laptop"), &saved, None).unwrap();
        assert_ne!(old, new);
        assert_eq!(
            flow.reached(old, Ok(Reached::Ssh(probe(true)))),
            Next::Nothing
        );
        assert_eq!(flow.lines()[0].state, CheckState::Running);

        flow.cancel();
        assert!(!flow.started());
        assert_eq!(
            flow.reached(new, Ok(Reached::Ssh(probe(true)))),
            Next::Nothing
        );
        flow.connected(new, Ok(()), &saved);
        assert_eq!(flow.ready(), None);
        // A later attempt never reuses a cancelled attempt's number.
        let (next, _) = flow.begin(&typed("build"), &saved, None).unwrap();
        assert!(next > new);
    }

    #[test]
    fn a_saved_machine_is_not_added_twice_and_a_taken_name_gets_a_number() {
        let mut saved = Machines::default();
        let transport = transport(&typed("build")).unwrap();
        saved.add("build", transport).unwrap();
        let mut flow = Flow::default();
        assert_eq!(
            flow.begin(&typed("build"), &saved, None),
            Err("build is already saved.".into())
        );
        assert!(!flow.started());

        // The same machine by another route is allowed, under a free name.
        let (epoch, _) = flow.begin(&typed("you@build"), &saved, None).unwrap();
        flow.reached(epoch, Ok(Reached::Ssh(probe(true))));
        flow.connected(epoch, Ok(()), &saved);
        assert_eq!(flow.ready().unwrap().name, "build 2");
        assert_eq!(free_name("Build", &saved), "Build 2");
        assert_eq!(free_name("laptop", &saved), "laptop");
    }

    #[test]
    fn a_saved_machine_may_keep_its_connection_or_take_a_free_one() {
        let mut saved = Machines::default();
        let ssh = Transport::Ssh {
            destination: SshDestination::new("you@build").unwrap(),
            port: Some(2222),
            store: Some("/srv/plait".into()),
        };
        let direct = Transport::Tailnet {
            host: "studio".into(),
            port: TAILNET_PORT,
        };
        let build = saved.add("build", ssh.clone()).unwrap();
        saved.add("studio", direct.clone()).unwrap();

        // A transport's fields describe it again exactly.
        let fields = super::typed(&ssh);
        assert_eq!(
            (
                fields.machine.as_str(),
                fields.ssh_port.as_str(),
                fields.store.as_str()
            ),
            ("you@build", "2222", "/srv/plait")
        );
        assert_eq!(transport(&fields), Ok(ssh.clone()));
        let direct_fields = super::typed(&direct);
        assert_eq!(
            (direct_fields.via, direct_fields.tailnet_port.as_str()),
            (Via::Tailnet, "")
        );
        assert_eq!(transport(&direct_fields), Ok(direct));
        let other = Transport::Tailnet {
            host: "studio".into(),
            port: 9000,
        };
        assert_eq!(transport(&super::typed(&other)), Ok(other));

        let mut flow = Flow::default();
        assert_eq!(
            flow.begin(&fields, &saved, None),
            Err("build is already saved.".into())
        );
        assert!(flow.begin(&fields, &saved, Some(&build)).is_ok());
        assert_eq!(
            flow.begin(&direct_fields, &saved, Some(&build)),
            Err("studio is already saved.".into())
        );
    }

    #[test]
    fn an_address_keeps_its_whole_self_as_a_name() {
        let saved = Machines::default();
        let mut flow = Flow::default();
        let fields = Typed {
            machine: "100.64.0.7".into(),
            via: Via::Tailnet,
            ..Typed::default()
        };
        let (epoch, _) = flow.begin(&fields, &saved, None).unwrap();
        flow.reached(epoch, Ok(Reached::Tailnet));
        flow.connected(epoch, Ok(()), &saved);
        assert_eq!(flow.ready().unwrap().name, "100.64.0.7");
    }
}
