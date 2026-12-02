//! The sentence that reads an automation back before it is created, and the
//! name suggested for it from its instructions.

use crate::next_runs::once_words;
use plait_protocol::host::automations::Schedule;

/// A suggested name is cut at a word so it stays one short line on a card.
pub const SUGGESTED_NAME_CHARS: usize = 48;

/// Where an automation works, in the words the sentence uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place<'a> {
    /// A worktree of its own, made from this project.
    OwnWorktree(&'a str),
    /// A plain folder, changed directly.
    InPlace(&'a str),
}

const FULL_WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const SHORT_WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// `a`, `a and b`, `a, b and c`.
fn listed(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The chosen days, Monday first as the form shows them.
fn weekly_days(days: &[u8]) -> Option<String> {
    let mut sorted: Vec<u8> = days.iter().copied().filter(|day| *day < 7).collect();
    // Sunday is 0 on the wire and last in the form.
    sorted.sort_unstable_by_key(|day| (day + 6) % 7);
    sorted.dedup();
    match sorted.as_slice() {
        [] => None,
        [one] => Some(FULL_WEEKDAYS[usize::from(*one)].to_owned()),
        several => {
            let names: Vec<&str> = several
                .iter()
                .map(|day| SHORT_WEEKDAYS[usize::from(*day)])
                .collect();
            Some(listed(&names))
        }
    }
}

/// How the sentence opens: `Every weekday at 09:00`. `None` for a schedule
/// this build cannot read.
pub fn when_words(schedule: &Schedule) -> Option<String> {
    Some(match schedule {
        Schedule::Unsupported => return None,
        Schedule::Once { at, .. } => format!("Once, on {}", once_words(at)?),
        Schedule::Hourly { minute, .. } => format!("Every hour at :{minute:02}"),
        Schedule::Daily { time, .. } => format!("Every day at {time}"),
        Schedule::Weekdays { time, .. } => format!("Every weekday at {time}"),
        Schedule::Weekly { days, time, .. } => {
            format!("Every {} at {time}", weekly_days(days)?)
        }
    })
}

/// Reads an automation back: `Every weekday at 09:00, Pi will work in
/// forecast on studio, in its own worktree.` The time zone is named only
/// when it is not `device_zone`, the one a reader would assume.
pub fn read_back(
    schedule: &Schedule,
    device_zone: Option<&str>,
    agent: &str,
    place: Place<'_>,
    machine: &str,
) -> Option<String> {
    let when = when_words(schedule)?;
    let zone = schedule.time_zone().trim();
    let zone = if zone.is_empty() || Some(zone) == device_zone.map(str::trim) {
        String::new()
    } else {
        format!(" ({zone})")
    };
    let (name, how) = match place {
        Place::OwnWorktree(name) => (name.trim(), "in its own worktree"),
        Place::InPlace(name) => (name.trim(), "in place"),
    };
    let (agent, machine) = (agent.trim(), machine.trim());
    if name.is_empty() || agent.is_empty() || machine.is_empty() {
        return None;
    }
    Some(format!(
        "{when}{zone}, {agent} will work in {name} on {machine}, {how}."
    ))
}

/// Words a name should not end on once it is cut short.
const TRAILING: [&str; 22] = [
    "a", "an", "and", "any", "at", "by", "for", "from", "in", "into", "its", "of", "on", "or",
    "since", "that", "the", "then", "to", "which", "with", "your",
];

/// A name from the first sentence of the instructions, cut at a word to
/// `SUGGESTED_NAME_CHARS`. `None` when there is nothing to name it by.
pub fn suggested_name(instructions: &str) -> Option<String> {
    let line = instructions.lines().find(|line| !line.trim().is_empty())?;
    let line = line.trim().trim_start_matches(['#', '-', '*', '>', ' ']);
    // A full stop inside a word, as in `v1.2` or `README.md`, ends nothing.
    let sentence_end = line.char_indices().find_map(|(at, c)| {
        let ends = matches!(c, '.' | '!' | '?' | ':' | ';')
            && line[at + c.len_utf8()..]
                .chars()
                .next()
                .is_none_or(char::is_whitespace);
        ends.then_some(at)
    });
    let sentence = &line[..sentence_end.unwrap_or(line.len())];
    let mut words: Vec<&str> = Vec::new();
    let mut used = 0;
    let mut cut = false;
    for word in sentence.split_whitespace() {
        let next = used + word.chars().count() + usize::from(!words.is_empty());
        if next > SUGGESTED_NAME_CHARS {
            cut = true;
            break;
        }
        used = next;
        words.push(word);
    }
    if cut {
        // A name cut after `the` reads as unfinished.
        while words.len() > 1
            && words.last().is_some_and(|word| {
                TRAILING.contains(&word.trim_end_matches(',').to_lowercase().as_str())
            })
        {
            words.pop();
        }
    }
    const ENDINGS: [char; 8] = [',', '.', ':', ';', '!', '?', '-', ' '];
    let name = words.join(" ");
    let name = name.trim_end_matches(ENDINGS);
    if !name.is_empty() {
        return Some(name.to_owned());
    }
    // One word longer than the limit: keep its start rather than nothing.
    let first: String = sentence
        .split_whitespace()
        .next()?
        .trim_end_matches(ENDINGS)
        .chars()
        .take(SUGGESTED_NAME_CHARS)
        .collect();
    (!first.is_empty()).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> String {
        "America/Chicago".to_owned()
    }

    #[test]
    fn each_kind_of_schedule_opens_the_sentence() {
        let cases = [
            (
                Schedule::Hourly {
                    minute: 5,
                    time_zone: zone(),
                },
                "Every hour at :05",
            ),
            (
                Schedule::Daily {
                    time: "07:30".into(),
                    time_zone: zone(),
                },
                "Every day at 07:30",
            ),
            (
                Schedule::Weekdays {
                    time: "09:00".into(),
                    time_zone: zone(),
                },
                "Every weekday at 09:00",
            ),
            (
                Schedule::Weekly {
                    days: vec![4],
                    time: "10:00".into(),
                    time_zone: zone(),
                },
                "Every Thursday at 10:00",
            ),
            (
                Schedule::Weekly {
                    days: vec![0, 5, 1, 5],
                    time: "10:00".into(),
                    time_zone: zone(),
                },
                "Every Mon, Fri and Sun at 10:00",
            ),
            (
                Schedule::Once {
                    at: "2026-12-04T09:00".into(),
                    time_zone: zone(),
                },
                "Once, on Fri, Dec 4 at 09:00",
            ),
        ];
        for (schedule, words) in cases {
            assert_eq!(when_words(&schedule).as_deref(), Some(words));
        }
    }

    #[test]
    fn a_schedule_that_cannot_be_read_opens_nothing() {
        assert_eq!(when_words(&Schedule::Unsupported), None);
        let no_days = Schedule::Weekly {
            days: vec![9],
            time: "10:00".into(),
            time_zone: zone(),
        };
        assert_eq!(when_words(&no_days), None);
        let no_date = Schedule::Once {
            at: "soon".into(),
            time_zone: zone(),
        };
        assert_eq!(when_words(&no_date), None);
    }

    #[test]
    fn the_sentence_names_the_agent_the_place_and_the_machine() {
        let weekdays = Schedule::Weekdays {
            time: "09:00".into(),
            time_zone: zone(),
        };
        assert_eq!(
            read_back(
                &weekdays,
                Some("America/Chicago"),
                "Pi",
                Place::OwnWorktree("forecast"),
                "studio"
            )
            .as_deref(),
            Some(
                "Every weekday at 09:00, Pi will work in forecast on studio, in its own worktree."
            )
        );
        assert_eq!(
            read_back(
                &weekdays,
                Some("America/Chicago"),
                "Claude Code",
                Place::InPlace("notes"),
                "This Mac"
            )
            .as_deref(),
            Some("Every weekday at 09:00, Claude Code will work in notes on This Mac, in place.")
        );
    }

    #[test]
    fn the_time_zone_is_named_only_when_it_is_not_the_devices() {
        let daily = Schedule::Daily {
            time: "07:30".into(),
            time_zone: "Europe/Paris".into(),
        };
        let place = Place::OwnWorktree("forecast");
        for device in [Some("America/Chicago"), None] {
            assert_eq!(
                read_back(&daily, device, "Pi", place, "studio").as_deref(),
                Some(
                    "Every day at 07:30 (Europe/Paris), Pi will work in forecast on studio, in its own worktree."
                )
            );
        }
        assert_eq!(
            read_back(&daily, Some(" Europe/Paris "), "Pi", place, "studio").as_deref(),
            Some("Every day at 07:30, Pi will work in forecast on studio, in its own worktree.")
        );
    }

    #[test]
    fn nothing_is_read_back_until_every_part_is_known() {
        let daily = Schedule::Daily {
            time: "07:30".into(),
            time_zone: zone(),
        };
        let place = Place::OwnWorktree("forecast");
        assert_eq!(
            read_back(&daily, None, "Pi", Place::InPlace(" "), "studio"),
            None
        );
        assert_eq!(read_back(&daily, None, "", place, "studio"), None);
        assert_eq!(read_back(&daily, None, "Pi", place, ""), None);
        assert_eq!(
            read_back(&Schedule::Unsupported, None, "Pi", place, "studio"),
            None
        );
    }

    #[test]
    fn a_name_is_the_first_sentence_cut_at_a_word() {
        let cases = [
            (
                "Check the docs for broken links.",
                "Check the docs for broken links",
            ),
            (
                "Read the Linear issues opened since the last run and reply with a short summary.",
                "Read the Linear issues opened since the last run",
            ),
            (
                "Summarize the pull requests merged into main since the last release.",
                "Summarize the pull requests merged into main",
            ),
            (
                "\n\n  Update dependencies: bump what is safe.\nThen run the tests.",
                "Update dependencies",
            ),
            ("# Nightly sweep\nRun every test.", "Nightly sweep"),
            ("- Review open pull requests", "Review open pull requests"),
            (
                "Upgrade to v1.2 and check README.md",
                "Upgrade to v1.2 and check README.md",
            ),
            (
                "Résumé les notes d'hier, s'il te plaît",
                "Résumé les notes d'hier, s'il te plaît",
            ),
        ];
        for (instructions, name) in cases {
            assert_eq!(suggested_name(instructions).as_deref(), Some(name));
        }
    }

    #[test]
    fn a_name_is_never_longer_than_the_limit() {
        let long = "Summarize ".repeat(30);
        let name = suggested_name(&long).unwrap();
        assert!(name.chars().count() <= SUGGESTED_NAME_CHARS, "{name}");
        assert_eq!(name, "Summarize Summarize Summarize Summarize");

        let one_word = "x".repeat(90);
        assert_eq!(
            suggested_name(&one_word).unwrap().chars().count(),
            SUGGESTED_NAME_CHARS
        );
    }

    #[test]
    fn instructions_with_nothing_to_say_suggest_no_name() {
        for empty in ["", "   ", "\n\n", "...", "# "] {
            assert_eq!(suggested_name(empty), None, "{empty:?}");
        }
    }
}
