//! When an automation will next run, by the rules its host uses.
//!
//! This follows `runtime/src/automations/schedule.ts` step for step, so the
//! times a form shows are the times the host will keep: a wall-clock time
//! that a spring-forward change skips moves forward by the gap, and one that
//! a fall-back change repeats runs once, at the earlier instant. The tests
//! here are the host's own cases.
use crate::{
    automation_form::{WallClock, ZoneRules},
    host::automations::Schedule,
};

const MINUTE_MS: i64 = 60_000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
/// Spans any real zone offset and transition with margin to spare.
const DST_PROBE_MS: i64 = 36 * HOUR_MS;
/// The most run times asked for at once, as on the host.
pub const MAX_COUNT: usize = 100;

fn offset_ms(rules: &ZoneRules, ms: i64) -> Option<i64> {
    rules
        .offset_at(ms.div_euclid(1000))
        .map(|seconds| i64::from(seconds) * 1000)
}

/// Days from 1970-01-01 to a civil date.
pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Turns a wall-clock time, written as if it were UTC, into its instant in
/// the zone.
fn resolve_wall_clock(target_as_utc: i64, rules: &ZoneRules) -> Option<i64> {
    let earlier = offset_ms(rules, target_as_utc - DST_PROBE_MS)?;
    let later = offset_ms(rules, target_as_utc + DST_PROBE_MS)?;
    if earlier == later {
        return Some(target_as_utc - earlier);
    }
    let before = target_as_utc - earlier;
    if offset_ms(rules, before)? == earlier {
        return Some(before);
    }
    let after = target_as_utc - later;
    if offset_ms(rules, after)? == later {
        return Some(after);
    }
    // A time the clocks skip: moved forward by the length of the gap.
    Some(before)
}

fn local_minute_at(whole_minute_ms: i64, offset: i64) -> i64 {
    (whole_minute_ms + offset)
        .div_euclid(MINUTE_MS)
        .rem_euclid(60)
}

/// The earliest whole minute in `(lo, hi]` whose offset differs from `lo`'s.
fn transition_after(lo: i64, hi: i64, lo_offset: i64, rules: &ZoneRules) -> Option<i64> {
    let (mut low, mut high) = (lo.div_euclid(MINUTE_MS), hi.div_euclid(MINUTE_MS));
    while high - low > 1 {
        let middle = (low + high).div_euclid(2);
        if offset_ms(rules, middle * MINUTE_MS)? == lo_offset {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(high * MINUTE_MS)
}

fn next_hourly(after: i64, minute: i64, rules: &ZoneRules) -> Option<i64> {
    let mut cursor = after.div_euclid(MINUTE_MS) * MINUTE_MS + MINUTE_MS;
    for _ in 0..4 {
        let offset = offset_ms(rules, cursor)?;
        let delta = (minute - local_minute_at(cursor, offset)).rem_euclid(60);
        let candidate = cursor + delta * MINUTE_MS;
        if delta == 0 || offset_ms(rules, candidate)? == offset {
            return Some(candidate);
        }
        cursor = transition_after(cursor, candidate, offset, rules)?;
    }
    None
}

/// The local date an instant falls on, as days from 1970-01-01.
fn local_day(ms: i64, rules: &ZoneRules) -> Option<i64> {
    Some((ms + offset_ms(rules, ms)?).div_euclid(DAY_MS))
}

/// 1970-01-01 was a Thursday; `0` is Sunday.
fn weekday_of(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}

/// `days` is sorted and not empty.
fn allowed_day_on_or_after(day: i64, days: &[i64]) -> i64 {
    let current = weekday_of(day);
    match days.iter().find(|allowed| **allowed >= current) {
        Some(allowed) => day + (allowed - current),
        None => day + (7 - current + days[0]),
    }
}

fn on_day(day: i64, time_minutes: i64, rules: &ZoneRules) -> Option<i64> {
    resolve_wall_clock(day * DAY_MS + time_minutes * MINUTE_MS, rules)
}

fn two_digits(text: &str) -> Option<i64> {
    (text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// `HH:mm` as minutes after midnight.
fn time_minutes(time: &str) -> Option<i64> {
    let (hour, minute) = time.split_once(':')?;
    let (hour, minute) = (two_digits(hour)?, two_digits(minute)?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// `YYYY-MM-DDTHH:mm`, written as if it were UTC.
fn once_as_utc(at: &str) -> Option<i64> {
    let (date, time) = at.split_once('T')?;
    let mut parts = date.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (year, month, day) = (
        year.parse::<i64>().ok()?,
        two_digits(month)?,
        two_digits(day)?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month as u32, day as u32);
    Some(days * DAY_MS + time_minutes(time)? * MINUTE_MS)
}

/// The days of the week a calendar schedule runs on, sorted, and its time.
fn calendar(schedule: &Schedule) -> Option<(Vec<i64>, i64)> {
    let (days, time): (Vec<i64>, &str) = match schedule {
        Schedule::Daily { time, .. } => ((0..7).collect(), time),
        Schedule::Weekdays { time, .. } => ((1..6).collect(), time),
        Schedule::Weekly { days, time, .. } => {
            let mut days: Vec<i64> = days.iter().map(|day| i64::from(*day)).collect();
            days.sort_unstable();
            days.dedup();
            if days.is_empty() || days.iter().any(|day| *day > 6) {
                return None;
            }
            (days, time)
        }
        _ => return None,
    };
    Some((days, time_minutes(time)?))
}

/// The instants, in milliseconds since 1970, at which `schedule` runs
/// strictly after `after_ms`: at most `count` of them, earliest first.
/// `rules` are those of the schedule's time zone. `None` means the schedule
/// or the zone could not be read; a one-time schedule already past gives an
/// empty list.
pub fn next_runs(
    schedule: &Schedule,
    rules: &ZoneRules,
    after_ms: i64,
    count: usize,
) -> Option<Vec<i64>> {
    let count = count.min(MAX_COUNT);
    if count == 0 {
        return Some(Vec::new());
    }
    match schedule {
        Schedule::Unsupported => None,
        Schedule::Once { at, .. } => {
            let instant = resolve_wall_clock(once_as_utc(at)?, rules)?;
            Some(if instant > after_ms {
                vec![instant]
            } else {
                Vec::new()
            })
        }
        Schedule::Hourly { minute, .. } => {
            if *minute > 59 {
                return None;
            }
            let mut runs = Vec::with_capacity(count);
            let mut cursor = after_ms;
            while runs.len() < count {
                cursor = next_hourly(cursor, i64::from(*minute), rules)?;
                runs.push(cursor);
            }
            Some(runs)
        }
        _ => {
            let (days, time) = calendar(schedule)?;
            // Start one local day early to stay safe across a change at midnight.
            let mut day = allowed_day_on_or_after(local_day(after_ms, rules)? - 1, &days);
            while on_day(day, time, rules)? <= after_ms {
                day = allowed_day_on_or_after(day + 1, &days);
            }
            let mut runs = Vec::with_capacity(count);
            while runs.len() < count {
                runs.push(on_day(day, time, rules)?);
                day = allowed_day_on_or_after(day + 1, &days);
            }
            Some(runs)
        }
    }
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A wall-clock day in words: `Tue, Dec 1`.
pub fn day_words(at: WallClock) -> String {
    let weekday = WEEKDAYS
        .get(usize::from(at.weekday))
        .copied()
        .unwrap_or_default();
    let month = MONTHS
        .get(at.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or_default();
    format!("{weekday}, {month} {}", at.day)
}

/// A run's time in words, on its zone's wall clock: `Tue, Dec 1 at 09:00`.
pub fn run_time_words(at: WallClock) -> String {
    format!("{} at {:02}:{:02}", day_words(at), at.hour, at.minute)
}

/// A one-time schedule's `YYYY-MM-DDTHH:mm` in words, on its own wall clock:
/// `Fri, Dec 4 at 09:00`. `None` when it does not read.
pub fn once_words(at: &str) -> Option<String> {
    let minutes = once_as_utc(at)?.div_euclid(MINUTE_MS);
    let day = minutes.div_euclid(24 * 60);
    let (date, _) = at.split_once('T')?;
    let mut parts = date.split('-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day_of_month = parts.next()?.parse().ok()?;
    let minute_of_day = minutes.rem_euclid(24 * 60);
    Some(run_time_words(WallClock {
        year,
        month,
        day: day_of_month,
        weekday: u8::try_from(weekday_of(day)).ok()?,
        hour: u8::try_from(minute_of_day / 60).ok()?,
        minute: u8::try_from(minute_of_day % 60).ok()?,
    }))
}

/// What a form says under a schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Upcoming {
    /// The next run times, on the wall clock of the schedule's time zone.
    Runs(Vec<String>),
    /// A one-time schedule whose time has passed: it will not run.
    Past,
}

/// The next three run times after `now_ms`, worded in the schedule's zone.
pub fn upcoming(schedule: &Schedule, rules: &ZoneRules, now_ms: i64) -> Option<Upcoming> {
    let runs = next_runs(schedule, rules, now_ms, 3)?;
    if runs.is_empty() {
        return Some(Upcoming::Past);
    }
    runs.into_iter()
        .map(|ms| rules.wall_clock(ms.div_euclid(1000)).map(run_time_words))
        .collect::<Option<Vec<_>>>()
        .map(Upcoming::Runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `2026-03-08T08:30:00Z`, or with `.999` milliseconds, as an instant.
    fn utc(text: &str) -> i64 {
        let text = text.strip_suffix('Z').expect("a UTC time");
        let (date, clock) = text.split_once('T').unwrap();
        let (clock, millis) = match clock.split_once('.') {
            Some((clock, millis)) => (clock, millis.parse::<i64>().unwrap()),
            None => (clock, 0),
        };
        let date: Vec<i64> = date.split('-').map(|part| part.parse().unwrap()).collect();
        let clock: Vec<i64> = clock.split(':').map(|part| part.parse().unwrap()).collect();
        days_from_civil(date[0], date[1] as u32, date[2] as u32) * DAY_MS
            + clock[0] * HOUR_MS
            + clock[1] * MINUTE_MS
            + clock.get(2).copied().unwrap_or(0) * 1000
            + millis
    }

    fn zone(name: &str) -> ZoneRules {
        ZoneRules::read(name).unwrap_or_else(|| panic!("this machine has no rules for {name}"))
    }

    fn daily(time: &str, zone: &str) -> Schedule {
        Schedule::Daily {
            time: time.into(),
            time_zone: zone.into(),
        }
    }

    fn hourly(minute: u8, zone: &str) -> Schedule {
        Schedule::Hourly {
            minute,
            time_zone: zone.into(),
        }
    }

    fn runs(schedule: &Schedule, zone_name: &str, after: &str, count: usize) -> Vec<i64> {
        next_runs(schedule, &zone(zone_name), utc(after), count).unwrap()
    }

    fn times(list: &[&str]) -> Vec<i64> {
        list.iter().map(|text| utc(text)).collect()
    }

    #[test]
    fn the_next_runs_of_each_kind_are_strictly_after() {
        let once = Schedule::Once {
            at: "2026-06-15T09:30".into(),
            time_zone: "UTC".into(),
        };
        assert_eq!(
            runs(&once, "UTC", "2026-06-15T09:29:59.999Z", 3),
            times(&["2026-06-15T09:30:00Z"])
        );
        assert!(runs(&once, "UTC", "2026-06-15T09:30:00Z", 3).is_empty());
        assert!(runs(&once, "UTC", "2026-06-15T10:00:00Z", 3).is_empty());

        let quarter_past = hourly(15, "UTC");
        assert_eq!(
            runs(&quarter_past, "UTC", "2026-06-15T09:15:00Z", 3),
            times(&[
                "2026-06-15T10:15:00Z",
                "2026-06-15T11:15:00Z",
                "2026-06-15T12:15:00Z"
            ])
        );
        assert!(runs(&quarter_past, "UTC", "2026-06-15T09:15:00Z", 0).is_empty());

        assert_eq!(
            runs(&daily("08:30", "UTC"), "UTC", "2026-06-15T08:30:00Z", 3),
            times(&[
                "2026-06-16T08:30:00Z",
                "2026-06-17T08:30:00Z",
                "2026-06-18T08:30:00Z"
            ])
        );

        // 2026-03-06 is a Friday; the next weekday runs cross the weekend.
        let weekdays = Schedule::Weekdays {
            time: "09:00".into(),
            time_zone: "UTC".into(),
        };
        assert_eq!(
            runs(&weekdays, "UTC", "2026-03-06T08:00:00Z", 3),
            times(&[
                "2026-03-06T09:00:00Z",
                "2026-03-09T09:00:00Z",
                "2026-03-10T09:00:00Z"
            ])
        );

        // 2026-03-08 is a Sunday; days are taken in week order however listed.
        let weekly = Schedule::Weekly {
            days: vec![5, 1, 3],
            time: "14:00".into(),
            time_zone: "UTC".into(),
        };
        assert_eq!(
            runs(&weekly, "UTC", "2026-03-08T00:00:00Z", 3),
            times(&[
                "2026-03-09T14:00:00Z",
                "2026-03-11T14:00:00Z",
                "2026-03-13T14:00:00Z"
            ])
        );
        // More than the host allows is cut to what it allows.
        assert_eq!(
            runs(&daily("08:30", "UTC"), "UTC", "2026-06-15T00:00:00Z", 500).len(),
            MAX_COUNT
        );
    }

    #[test]
    fn spring_forward_and_fall_back_follow_the_hosts_rules() {
        let chicago = "America/Chicago";
        // 2026-03-08: 02:00 CST jumps to 03:00 CDT. The missing 02:30 moves
        // forward by the gap to 03:30 CDT.
        assert_eq!(
            runs(&daily("02:30", chicago), chicago, "2026-03-07T00:00:00Z", 3),
            times(&[
                "2026-03-07T08:30:00Z",
                "2026-03-08T08:30:00Z",
                "2026-03-09T07:30:00Z"
            ])
        );
        // 2026-11-01: 01:00 to 01:59 repeats. 02:30 runs once, in CST.
        let fall = runs(&daily("02:30", chicago), chicago, "2026-10-31T00:00:00Z", 3);
        assert_eq!(
            fall,
            times(&[
                "2026-10-31T07:30:00Z",
                "2026-11-01T08:30:00Z",
                "2026-11-02T08:30:00Z"
            ])
        );
        assert_eq!(fall[1] - fall[0], 25 * HOUR_MS);
        // 01:30 is inside the repeated hour and runs once, at the earlier instant.
        assert_eq!(
            runs(&daily("01:30", chicago), chicago, "2026-10-31T00:00:00Z", 3),
            times(&[
                "2026-10-31T06:30:00Z",
                "2026-11-01T06:30:00Z",
                "2026-11-02T07:30:00Z"
            ])
        );
        assert_eq!(
            runs(&daily("01:30", chicago), chicago, "2026-11-01T06:30:00Z", 1),
            times(&["2026-11-02T07:30:00Z"])
        );
        // East of Greenwich: Berlin's repeated 02:30 runs at the earlier, summer-time instant.
        assert_eq!(
            runs(
                &daily("02:30", "Europe/Berlin"),
                "Europe/Berlin",
                "2026-10-24T23:00:00Z",
                2
            ),
            times(&["2026-10-25T00:30:00Z", "2026-10-26T01:30:00Z"])
        );
        // Hourly runs every real hour across both changes.
        assert_eq!(
            runs(&hourly(30, chicago), chicago, "2026-03-08T06:30:00Z", 3),
            times(&[
                "2026-03-08T07:30:00Z",
                "2026-03-08T08:30:00Z",
                "2026-03-08T09:30:00Z"
            ])
        );
        assert_eq!(
            runs(&hourly(30, chicago), chicago, "2026-11-01T05:30:00Z", 3),
            times(&[
                "2026-11-01T06:30:00Z",
                "2026-11-01T07:30:00Z",
                "2026-11-01T08:30:00Z"
            ])
        );
    }

    #[test]
    fn hourly_lands_on_the_local_minute_in_half_hour_zones() {
        // India is five and a half hours ahead: local :15 is UTC :45.
        assert_eq!(
            runs(
                &hourly(15, "Asia/Kolkata"),
                "Asia/Kolkata",
                "2026-06-15T00:00:00Z",
                2
            ),
            times(&["2026-06-15T00:45:00Z", "2026-06-15T01:45:00Z"])
        );
        // Lord Howe Island moves its clocks by half an hour. Every run is on
        // local minute 10, before and after the change on 2026-04-05.
        let lord_howe = zone("Australia/Lord_Howe");
        let list = next_runs(
            &hourly(10, "Australia/Lord_Howe"),
            &lord_howe,
            utc("2026-04-04T12:00:00Z"),
            8,
        )
        .unwrap();
        assert_eq!(list.len(), 8);
        for (index, run) in list.iter().enumerate() {
            let local = lord_howe.wall_clock(run.div_euclid(1000)).unwrap();
            assert_eq!(local.minute, 10, "run {index}");
        }
        assert!(list.windows(2).all(|pair| pair[1] > pair[0]));
        // The half-hour change makes one gap ninety minutes long.
        assert!(
            list.windows(2)
                .any(|pair| pair[1] - pair[0] == 90 * MINUTE_MS)
        );
    }

    #[test]
    fn a_schedule_that_cannot_be_read_gives_nothing() {
        let utc_rules = zone("UTC");
        for schedule in [
            Schedule::Unsupported,
            daily("24:00", "UTC"),
            daily("9:00", "UTC"),
            hourly(60, "UTC"),
            Schedule::Weekly {
                days: Vec::new(),
                time: "09:00".into(),
                time_zone: "UTC".into(),
            },
            Schedule::Weekly {
                days: vec![7],
                time: "09:00".into(),
                time_zone: "UTC".into(),
            },
            Schedule::Once {
                at: "2026-13-01T09:00".into(),
                time_zone: "UTC".into(),
            },
            Schedule::Once {
                at: "tomorrow".into(),
                time_zone: "UTC".into(),
            },
        ] {
            assert_eq!(next_runs(&schedule, &utc_rules, 0, 3), None, "{schedule:?}");
        }
    }

    #[test]
    fn the_next_three_runs_are_worded_in_the_schedules_zone() {
        let new_york = zone("America/New_York");
        let weekdays = Schedule::Weekdays {
            time: "09:00".into(),
            time_zone: "America/New_York".into(),
        };
        // Friday 2026-03-06, 15:00 in New York; the clocks change that Sunday.
        assert_eq!(
            upcoming(&weekdays, &new_york, utc("2026-03-06T20:00:00Z")),
            Some(Upcoming::Runs(vec![
                "Mon, Mar 9 at 09:00".into(),
                "Tue, Mar 10 at 09:00".into(),
                "Wed, Mar 11 at 09:00".into(),
            ]))
        );
        let once = |at: &str| Schedule::Once {
            at: at.into(),
            time_zone: "America/New_York".into(),
        };
        assert_eq!(
            upcoming(
                &once("2026-03-07T08:15"),
                &new_york,
                utc("2026-03-06T20:00:00Z")
            ),
            Some(Upcoming::Runs(vec!["Sat, Mar 7 at 08:15".into()]))
        );
        assert_eq!(
            upcoming(
                &once("2026-03-06T08:15"),
                &new_york,
                utc("2026-03-06T20:00:00Z")
            ),
            Some(Upcoming::Past)
        );
        assert_eq!(upcoming(&Schedule::Unsupported, &new_york, 0), None);
    }
}
