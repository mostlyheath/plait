//! What the automation form's pickers list: times, minutes, dates and time
//! zones. Each list is a convenience over a value the person may also type.

use crate::{
    automation_form::{ZoneRules, parse_date, validate_time_zone},
    next_runs::{day_words, days_from_civil},
};
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const DAY_SECS: i64 = 86_400;

/// A list of zone names is a few kilobytes; more is not one to read.
const MAX_TAB_BYTES: u64 = 512 * 1024;
/// More names than any zone database has, so a strange folder stays bounded.
const MAX_ZONES: usize = 2048;

/// Every half hour of the day, as the host writes a time: `09:00`, `09:30`.
pub fn time_choices() -> Vec<String> {
    (0..48)
        .map(|half| format!("{:02}:{:02}", half / 2, (half % 2) * 30))
        .collect()
}

/// Every five minutes of the hour, for an hourly schedule.
pub fn minute_choices() -> Vec<u8> {
    (0..12).map(|step| step * 5).collect()
}

/// `:05`, the way an hourly schedule's minute is said.
pub fn minute_words(minute: u8) -> String {
    format!(":{minute:02}")
}

/// A day the date picker offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateChoice {
    /// `YYYY-MM-DD`, as the form keeps it.
    pub date: String,
    /// `Fri, Dec 4`.
    pub words: String,
    /// `Today` or `Tomorrow`, for the first two.
    pub note: Option<&'static str>,
}

fn days_of(date: &str) -> Option<i64> {
    let date = parse_date(date).ok()?;
    let mut parts = date.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    Some(days_from_civil(year, month, day))
}

fn choice_on(days: i64, today: i64) -> Option<DateChoice> {
    // UTC needs no zone file: this only turns a day number into a calendar day.
    let at = ZoneRules::read("UTC")?.wall_clock(days * DAY_SECS)?;
    Some(DateChoice {
        date: format!("{:04}-{:02}-{:02}", at.year, at.month, at.day),
        words: day_words(at),
        note: match days - today {
            0 => Some("Today"),
            1 => Some("Tomorrow"),
            _ => None,
        },
    })
}

/// A date in words, `Fri, Dec 4`, with the year when it is not `today`'s.
/// `None` for a date that does not read.
pub fn date_words(date: &str, today: &str) -> Option<String> {
    let days = days_of(date)?;
    let choice = choice_on(days, days)?;
    let year = &parse_date(date).ok()?[..4];
    let this_year = parse_date(today)
        .ok()
        .is_some_and(|today| &today[..4] == year);
    Some(if this_year {
        choice.words
    } else {
        format!("{}, {year}", choice.words)
    })
}

/// `count` days from `today`, today first. Empty when `today` does not read.
pub fn date_choices(today: &str, count: usize) -> Vec<DateChoice> {
    let Some(start) = days_of(today) else {
        return Vec::new();
    };
    (0..count)
        .filter_map(|ahead| choice_on(start + i64::try_from(ahead).ok()?, start))
        .collect()
}

/// The zone names in a `zone1970.tab` or `zone.tab`: the third column of
/// each line that is not a comment. Names that would not validate are left out.
pub fn zone_names(tab: &str) -> Vec<String> {
    tab.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split('\t').nth(2))
        .filter_map(|name| validate_time_zone(name).ok())
        .take(MAX_ZONES)
        .collect()
}

fn read_tab(root: &Path) -> Option<Vec<String>> {
    // `zone1970.tab` lists each zone once; older systems have only `zone.tab`.
    ["zone1970.tab", "zone.tab"].into_iter().find_map(|name| {
        let mut text = String::new();
        File::open(root.join(name))
            .ok()?
            .take(MAX_TAB_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        let names = zone_names(&text);
        (!names.is_empty()).then_some(names)
    })
}

/// A zone folder or file is named like `America` or `New_York`; the
/// database's own files (`posixrules`, `zone.tab`, `+VERSION`) are not.
fn zone_part(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
}

/// Without a table, the folder itself says which zones exist. Three levels
/// is as deep as a name goes (`America/Argentina/Ushuaia`).
fn walk(root: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let mut pending: Vec<(PathBuf, String, u8)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((folder, prefix, depth)) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Some(part) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if !zone_part(&part) || names.len() >= MAX_ZONES {
                continue;
            }
            let name = if prefix.is_empty() {
                part
            } else {
                format!("{prefix}/{part}")
            };
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < 2 => {
                    pending.push((entry.path(), name, depth + 1));
                }
                Ok(kind) if kind.is_file() || kind.is_symlink() => {
                    names.extend(validate_time_zone(&name).ok());
                }
                _ => {}
            }
        }
    }
    names
}

/// The time zones under one zone database folder, sorted, `UTC` first.
/// `None` when the folder holds none.
pub fn zones_under(root: &Path) -> Option<Vec<String>> {
    let found = read_tab(root).unwrap_or_else(|| walk(root));
    if found.is_empty() {
        return None;
    }
    let sorted: BTreeSet<String> = found.into_iter().filter(|name| name != "UTC").collect();
    Some(std::iter::once("UTC".to_owned()).chain(sorted).collect())
}

/// This device's time zones, for the picker. Reads the zone database, so
/// call it on a background executor, never in render. Only `UTC` when the
/// device has no database to read.
pub fn read_time_zones() -> Vec<String> {
    crate::automation_form::ZONEINFO_ROOTS
        .into_iter()
        .find_map(|root| zones_under(Path::new(root)))
        .unwrap_or_else(|| vec!["UTC".to_owned()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_every_half_hour_as_the_host_writes_them() {
        let times = time_choices();
        assert_eq!(times.len(), 48);
        assert_eq!(times[0], "00:00");
        assert_eq!(times[1], "00:30");
        assert_eq!(times[18], "09:00");
        assert_eq!(times[47], "23:30");
        for time in &times {
            assert_eq!(
                crate::automation_form::parse_hh_mm(time).as_deref(),
                Ok(time.as_str())
            );
        }
        assert_eq!(
            minute_choices(),
            [0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55]
        );
        assert_eq!(minute_words(5), ":05");
    }

    #[test]
    fn dates_run_on_from_today_across_a_month_and_a_year() {
        let days = date_choices("2026-12-30", 4);
        let listed: Vec<(&str, &str, Option<&str>)> = days
            .iter()
            .map(|day| (day.date.as_str(), day.words.as_str(), day.note))
            .collect();
        assert_eq!(
            listed,
            [
                ("2026-12-30", "Wed, Dec 30", Some("Today")),
                ("2026-12-31", "Thu, Dec 31", Some("Tomorrow")),
                ("2027-01-01", "Fri, Jan 1", None),
                ("2027-01-02", "Sat, Jan 2", None),
            ]
        );
        // A leap day is a day like any other.
        assert_eq!(date_choices("2028-02-28", 3)[1].date, "2028-02-29");
        assert!(date_choices("someday", 3).is_empty());
        assert!(date_choices("2026-12-30", 0).is_empty());
    }

    #[test]
    fn a_date_is_said_with_its_year_only_when_that_is_not_this_year() {
        assert_eq!(
            date_words("2026-12-04", "2026-12-02").as_deref(),
            Some("Fri, Dec 4")
        );
        assert_eq!(
            date_words("2027-03-01", "2026-12-02").as_deref(),
            Some("Mon, Mar 1, 2027")
        );
        // Today unknown: the year is said rather than assumed.
        assert_eq!(
            date_words("2026-12-04", "").as_deref(),
            Some("Fri, Dec 4, 2026")
        );
        assert_eq!(date_words("2026-02-30", "2026-12-02"), None);
        assert_eq!(date_words("tomorrow", "2026-12-02"), None);
    }

    #[test]
    fn a_zone_table_gives_its_third_column() {
        let tab = "# comment\n#codes\tcoordinates\tTZ\tcomments\nAD\t+4230+00131\tEurope/Andorra\nAE,OM\t+2518+05518\tAsia/Dubai\tCrozet\nXX\t+0000+00000\t../etc/passwd\nshort line\n";
        assert_eq!(zone_names(tab), ["Europe/Andorra", "Asia/Dubai"]);
        assert!(zone_names("").is_empty());
    }

    #[test]
    fn zones_are_read_from_the_table_or_else_from_the_folder() {
        let scratch = std::env::temp_dir().join(format!("plait-zones-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        let with_table = scratch.join("table");
        std::fs::create_dir_all(&with_table).unwrap();
        std::fs::write(
            with_table.join("zone1970.tab"),
            "US\t+404251-0740023\tAmerica/New_York\nFR\t+4852+00220\tEurope/Paris\n",
        )
        .unwrap();
        assert_eq!(
            zones_under(&with_table).unwrap(),
            ["UTC", "America/New_York", "Europe/Paris"]
        );

        // No table: the folder's own names, never the database's other files.
        let bare = scratch.join("bare");
        std::fs::create_dir_all(bare.join("America/Argentina")).unwrap();
        std::fs::create_dir_all(bare.join("posix/America")).unwrap();
        for file in [
            "UTC",
            "America/Chicago",
            "America/Argentina/Ushuaia",
            "posix/America/Chicago",
            "posixrules",
            "tzdata.zi",
            "+VERSION",
        ] {
            std::fs::write(bare.join(file), b"TZif").unwrap();
        }
        assert_eq!(
            zones_under(&bare).unwrap(),
            ["UTC", "America/Argentina/Ushuaia", "America/Chicago"]
        );

        assert_eq!(zones_under(&scratch.join("missing")), None);
        std::fs::remove_dir_all(&scratch).unwrap();
    }

    #[test]
    fn this_devices_zones_always_include_utc() {
        let zones = read_time_zones();
        assert_eq!(zones.first().map(String::as_str), Some("UTC"));
        assert_eq!(zones.iter().filter(|zone| *zone == "UTC").count(), 1);
    }
}
