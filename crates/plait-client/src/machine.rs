//! The local machine's display name.

/// Shown when the system gives no usable hostname.
pub const FALLBACK_NAME: &str = "This machine";

/// The host name, without a domain: `Workstation.local` is shown as `Workstation`.
#[cfg(feature = "local-host")]
pub fn local_name() -> String {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer is valid for its length; the result is NUL-terminated
    // or truncated, and only the bytes before the first NUL are read.
    let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    if result != 0 {
        return FALLBACK_NAME.into();
    }
    let end = buffer
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(buffer.len());
    display_name(&String::from_utf8_lossy(&buffer[..end]))
}

/// Keep the first label of a host name and drop control characters.
pub fn display_name(raw: &str) -> String {
    let name: String = raw
        .split('.')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let name = name.trim();
    if name.is_empty() {
        FALLBACK_NAME.into()
    } else {
        name.into()
    }
}

/// The state of the window's link to its machine's host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    Connecting,
    Offline,
}

impl Link {
    pub fn word(self) -> &'static str {
        match self {
            Self::Connected => "Connected",
            Self::Connecting => "Connecting…",
            Self::Offline => "Offline",
        }
    }
}

/// What a machine's name says in full where only the name is drawn: the name,
/// how it is reached (`This Mac`, `SSH you@host`), and the link's state.
pub fn summary(name: &str, reach: &str, link: Link) -> String {
    format!("{name} · {reach} · {}", link.word())
}

/// How a window reaches its machine, in a word, for the switcher's hint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    ThisMac,
    Ssh,
    Tailscale,
}

impl Reach {
    pub fn word(self) -> &'static str {
        match self {
            Self::ThisMac => "This Mac",
            Self::Ssh => "SSH",
            Self::Tailscale => "Tailscale",
        }
    }
}

/// The hint beside the machine's name in the switcher. Connected, it says
/// how the machine is reached. Otherwise it says the link's state, so that
/// state is never told by the colour of the dot alone. While the window is
/// moving to another machine it names that machine.
pub fn switcher_hint(name: &str, reach: Reach, link: Link, switching_to: Option<&str>) -> String {
    match (switching_to, link) {
        (Some(target), _) => format!("→ {target}…"),
        // A window with no project yet is named `This Mac`; once is enough.
        (None, Link::Connected) if name == reach.word() => String::new(),
        (None, Link::Connected) => reach.word().to_owned(),
        (None, link) => link.word().to_owned(),
    }
}

/// Every window names its machine, so two windows are told apart.
pub fn window_title(name: &str) -> String {
    format!("Plait — {name}")
}

/// The message box's machine label. The short form is the name alone, beside
/// its glyph, for a row with no room for the words.
pub fn runs_on(name: &str, short: bool) -> String {
    if short {
        name.to_owned()
    } else {
        format!("Runs on {name}")
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "local-host")]
    use super::local_name;
    use super::{
        FALLBACK_NAME, Link, Reach, display_name, runs_on, summary, switcher_hint, window_title,
    };

    #[test]
    fn the_switcher_hints_at_the_reach_or_says_a_state_that_is_not_connected() {
        let hint = |link, to| switcher_hint("studio", Reach::Ssh, link, to);
        assert_eq!(hint(Link::Connected, None), "SSH");
        assert_eq!(hint(Link::Connecting, None), "Connecting…");
        assert_eq!(hint(Link::Offline, None), "Offline");
        assert_eq!(hint(Link::Connecting, Some("build")), "→ build…");
        assert_eq!(
            switcher_hint("laptop", Reach::ThisMac, Link::Connected, None),
            "This Mac"
        );
        assert_eq!(
            switcher_hint("build", Reach::Tailscale, Link::Connected, None),
            "Tailscale"
        );
        // Named `This Mac` already: the hint does not say it twice.
        assert_eq!(
            switcher_hint("This Mac", Reach::ThisMac, Link::Connected, None),
            ""
        );
        assert_eq!(
            switcher_hint("This Mac", Reach::ThisMac, Link::Offline, None),
            "Offline"
        );
    }

    #[test]
    fn a_machine_is_named_with_its_reach_and_state() {
        assert_eq!(
            summary("studio", "This Mac", Link::Connected),
            "studio · This Mac · Connected"
        );
        assert_eq!(
            summary("build", "SSH you@build", Link::Offline),
            "build · SSH you@build · Offline"
        );
        assert_eq!(Link::Connecting.word(), "Connecting…");
        assert_eq!(window_title("studio"), "Plait — studio");
        assert_eq!(runs_on("studio", false), "Runs on studio");
        assert_eq!(runs_on("studio", true), "studio");
    }

    #[test]
    fn domain_and_control_characters_are_removed() {
        assert_eq!(display_name("Workstation.local"), "Workstation");
        assert_eq!(display_name("studio"), "studio");
        assert_eq!(display_name("build-01.example.com"), "build-01");
        assert_eq!(display_name("lap\u{7}top"), "laptop");
        assert_eq!(display_name(""), FALLBACK_NAME);
        assert_eq!(display_name(".local"), FALLBACK_NAME);
        assert_eq!(display_name("  "), FALLBACK_NAME);
    }

    #[test]
    #[cfg(feature = "local-host")]
    fn this_machine_has_a_name() {
        assert!(!local_name().is_empty());
    }
}
