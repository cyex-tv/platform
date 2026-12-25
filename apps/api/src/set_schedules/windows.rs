//! The time math of set schedules (ADR 0065), with no database, so it is tested on its own.
//!
//! A schedule is a rule; a rule makes windows, each a span of real time (UTC). A weekly rule's
//! times are wall-clock times in its IANA zone: "23:00-07:00" starts at 23:00 local time on each
//! picked day and ends at 07:00 the next morning, whatever the UTC offset is that night. Across a
//! DST change a window is an hour shorter or longer. A local time that doesn't exist (the hour
//! skipped in spring) moves forward by the gap; one that happens twice (the hour repeated in
//! autumn) is the first. A window whose start moves past its end that way is skipped that night.

use chrono::{DateTime, TimeDelta, Utc};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime as Civil};
use jiff::tz::TimeZone;

/// How long a one-off switch may last.
pub const MAX_ONCE_DAYS: i64 = 31;
/// How far ahead a one-off switch may start.
pub const MAX_AHEAD_DAYS: i64 = 365;
/// How far ahead clashes are looked for: a year of weekly windows, which also covers the weeks
/// in which two zones change their clocks on different dates.
const CLASH_HORIZON_DAYS: i64 = 372;

/// Every day of the week, as a `days` mask (bit 0 is Monday).
pub const EVERY_DAY: u8 = 0b111_1111;

/// One schedule's rule.
#[derive(Clone, Debug)]
pub enum Rule {
    /// From `starts` until `ends`, once.
    Once {
        starts: DateTime<Utc>,
        ends: DateTime<Utc>,
    },
    /// On each day in `days` (bit 0 Monday .. bit 6 Sunday) from `start` until `end`, minutes
    /// after local midnight in `zone`. An `end` at or before `start` is the next day.
    Weekly {
        days: u8,
        start: u16,
        end: u16,
        zone: TimeZone,
    },
}

/// A span of real time a schedule's set is active: from `starts`, up to but not including `ends`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub starts: DateTime<Utc>,
    pub ends: DateTime<Utc>,
}

/// The zone named `name` ("Europe/Berlin"), from the bundled time zone database.
pub fn zone(name: &str) -> Option<TimeZone> {
    let name = name.trim();
    if name.is_empty() || name.len() > 64 {
        return None;
    }
    TimeZone::get(name).ok()
}

fn to_chrono(ts: Timestamp) -> DateTime<Utc> {
    DateTime::from_timestamp(ts.as_second(), 0).unwrap_or_default()
}

fn to_jiff(at: DateTime<Utc>) -> Timestamp {
    Timestamp::from_second(at.timestamp()).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// The real time of local `minute` on `date` in `zone`: a skipped time moves forward by the gap,
/// a repeated one is the first.
fn local(zone: &TimeZone, date: Date, minute: u16) -> Option<DateTime<Utc>> {
    let hour = i8::try_from(minute / 60).ok()?;
    let min = i8::try_from(minute % 60).ok()?;
    let civil = date.at(hour, min, 0, 0);
    let zoned = zone.to_ambiguous_zoned(civil).compatible().ok()?;
    Some(to_chrono(zoned.timestamp()))
}

/// The local date of `at` in `zone`.
fn local_date(zone: &TimeZone, at: DateTime<Utc>) -> Date {
    to_jiff(at).to_zoned(zone.clone()).date()
}

/// Today's date in `zone`, for the seasons' dates (ADR 0063).
pub fn today(zone: &TimeZone, at: DateTime<Utc>) -> Option<chrono::NaiveDate> {
    let date = local_date(zone, at);
    chrono::NaiveDate::from_ymd_opt(
        date.year().into(),
        date.month().try_into().ok()?,
        date.day().try_into().ok()?,
    )
}

/// "2026-12-18T18:00" (what a date and time field sends) as a real time in `zone`.
pub fn parse_local(raw: &str, zone: &TimeZone) -> Option<DateTime<Utc>> {
    let civil: Civil = raw.trim().parse().ok()?;
    let zoned = zone.to_ambiguous_zoned(civil).compatible().ok()?;
    Some(to_chrono(zoned.timestamp()))
}

/// "23:00" as minutes after midnight.
pub fn parse_hhmm(raw: &str) -> Option<u16> {
    let (h, m) = raw.trim().split_once(':')?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 {
        return None;
    }
    let h: u16 = h.parse().ok()?;
    let m: u16 = m.parse().ok()?;
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Minutes after midnight as "07:00".
pub fn hhmm(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// `at` in `zone` as the cyex date and 24-hour time: "2026/12/18 18:00".
pub fn local_text(at: DateTime<Utc>, zone: &TimeZone) -> String {
    let z = to_jiff(at).to_zoned(zone.clone());
    format!(
        "{:04}/{:02}/{:02} {:02}:{:02}",
        z.year(),
        z.month(),
        z.day(),
        z.hour(),
        z.minute()
    )
}

impl Rule {
    /// The windows that overlap `[from, to)`, by start.
    pub fn windows(&self, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Window> {
        match self {
            Self::Once { starts, ends } => {
                if *starts < to && *ends > from && ends > starts {
                    vec![Window {
                        starts: *starts,
                        ends: *ends,
                    }]
                } else {
                    Vec::new()
                }
            }
            Self::Weekly {
                days,
                start,
                end,
                zone,
            } => {
                let mut out = Vec::new();
                // A window starts at most a day (and a DST hour) before it ends, so the day before
                // `from` is the first that can reach into the range.
                let Ok(mut date) = local_date(zone, from).yesterday() else {
                    return out;
                };
                let last = local_date(zone, to);
                while date <= last {
                    let bit = 1u8 << date.weekday().to_monday_zero_offset();
                    if days & bit != 0 {
                        let end_date = if end <= start {
                            date.tomorrow().ok()
                        } else {
                            Some(date)
                        };
                        if let (Some(s), Some(e)) = (
                            local(zone, date, *start),
                            end_date.and_then(|d| local(zone, d, *end)),
                        ) && e > s
                            && s < to
                            && e > from
                        {
                            out.push(Window { starts: s, ends: e });
                        }
                    }
                    let Ok(next) = date.tomorrow() else { break };
                    date = next;
                }
                out
            }
        }
    }

    /// The window running at `now`, if any.
    pub fn current(&self, now: DateTime<Utc>) -> Option<Window> {
        self.windows(now, now + TimeDelta::seconds(1))
            .into_iter()
            .find(|w| w.starts <= now && now < w.ends)
    }

    /// The first window that starts after `now`, within eight days (a weekly rule always has one
    /// by then) or, for a one-off, whenever it starts.
    pub fn next_start(&self, now: DateTime<Utc>) -> Option<Window> {
        let to = match self {
            Self::Once { ends, .. } => *ends,
            Self::Weekly { .. } => now + TimeDelta::days(8),
        };
        self.windows(now, to).into_iter().find(|w| w.starts > now)
    }
}

/// Where two rules first overlap from `now` on (looking a year ahead, or to the end of the later
/// one-off): the first window of `a` that clashes and the time the overlap starts.
pub fn first_clash(a: &Rule, b: &Rule, now: DateTime<Utc>) -> Option<(Window, DateTime<Utc>)> {
    let mut to = now + TimeDelta::days(CLASH_HORIZON_DAYS);
    for r in [a, b] {
        if let Rule::Once { ends, .. } = r {
            to = to.max(*ends);
        }
    }
    let wa = a.windows(now, to);
    let wb = b.windows(now, to);
    let (mut i, mut j) = (0, 0);
    while i < wa.len() && j < wb.len() {
        let (x, y) = (wa[i], wb[j]);
        if x.starts < y.ends && y.starts < x.ends {
            return Some((x, x.starts.max(y.starts).max(now)));
        }
        if x.ends <= y.ends {
            i += 1;
        } else {
            j += 1;
        }
    }
    None
}

/// What happens next on a channel's schedules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Next {
    pub at: DateTime<Utc>,
    /// The rule (by index) whose window starts then; `None` when the running window ends and the
    /// channel goes back to its normal set.
    pub starts: Option<usize>,
}

/// The running rule (by index) and window at `now`, if any.
pub fn running(rules: &[Rule], now: DateTime<Utc>) -> Option<(usize, Window)> {
    rules
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.current(now).map(|w| (i, w)))
        .min_by_key(|(_, w)| w.starts)
}

/// The next change at `now`: the running window's end, or the next start, whichever comes first.
/// A window that starts right as the running one ends is that start.
pub fn next_change(rules: &[Rule], now: DateTime<Utc>) -> Option<Next> {
    let end = running(rules, now).map(|(_, w)| w.ends);
    let start = rules
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.next_start(now).map(|w| (i, w.starts)))
        .min_by_key(|(_, at)| *at);
    match (end, start) {
        (Some(e), Some((i, s))) if s <= e => Some(Next {
            at: s,
            starts: Some(i),
        }),
        (Some(e), _) => Some(Next {
            at: e,
            starts: None,
        }),
        (None, Some((i, s))) => Some(Next {
            at: s,
            starts: Some(i),
        }),
        (None, None) => None,
    }
}

/// Days as a short phrase: "every day", "on weekdays", "on weekends", "on Mon, Wed, Fri".
pub fn days_text(days: u8) -> String {
    const NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    match days & EVERY_DAY {
        EVERY_DAY => "every day".to_owned(),
        0b001_1111 => "on weekdays".to_owned(),
        0b110_0000 => "on weekends".to_owned(),
        d => {
            let picked: Vec<&str> = (0..7)
                .filter(|i| d & (1 << i) != 0)
                .map(|i| NAMES[i])
                .collect();
            format!("on {}", picked.join(", "))
        }
    }
}

/// A rule as the sentence the site shows: "Night, every day 23:00-07:00",
/// "Subathon, 2026/12/18 18:00 until 2026/12/21 08:00".
pub fn sentence(rule: &Rule, set_name: &str, zone: &TimeZone) -> String {
    match rule {
        Rule::Once { starts, ends } => format!(
            "{set_name}, {} until {}",
            local_text(*starts, zone),
            local_text(*ends, zone)
        ),
        Rule::Weekly {
            days, start, end, ..
        } => format!(
            "{set_name}, {} {}-{}",
            days_text(*days),
            hhmm(*start),
            hhmm(*end)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn berlin() -> TimeZone {
        zone("Europe/Berlin").unwrap()
    }

    fn weekly(days: u8, start: &str, end: &str, z: TimeZone) -> Rule {
        Rule::Weekly {
            days,
            start: parse_hhmm(start).unwrap(),
            end: parse_hhmm(end).unwrap(),
            zone: z,
        }
    }

    #[test]
    fn zones_and_times_parse() {
        assert!(zone("Europe/Berlin").is_some());
        assert!(zone("America/New_York").is_some());
        assert!(zone("Mars/Olympus").is_none());
        assert!(zone("").is_none());
        assert_eq!(parse_hhmm("23:00"), Some(1380));
        assert_eq!(parse_hhmm("7:05"), Some(425));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("12"), None);
        assert_eq!(hhmm(425), "07:05");
        assert_eq!(
            parse_local("2026-12-18T18:00", &berlin()),
            Some(utc("2026-12-18T17:00:00Z"))
        );
        assert_eq!(parse_local("tomorrow", &berlin()), None);
    }

    #[test]
    fn overnight_window_runs_into_the_next_morning() {
        let r = weekly(EVERY_DAY, "23:00", "07:00", berlin());
        // 2026-12-11 23:30 in Berlin (UTC+1).
        let w = r.current(utc("2026-12-11T22:30:00Z")).unwrap();
        assert_eq!(w.starts, utc("2026-12-11T22:00:00Z"));
        assert_eq!(w.ends, utc("2026-12-12T06:00:00Z"));
        // Still on at 06:59 the next morning, off at 07:00.
        assert!(r.current(utc("2026-12-12T05:59:00Z")).is_some());
        assert!(r.current(utc("2026-12-12T06:00:00Z")).is_none());
        assert!(r.current(utc("2026-12-12T12:00:00Z")).is_none());
    }

    #[test]
    fn week_wraps_from_sunday_to_monday() {
        // Sundays only, 22:00-02:00: runs into Monday.
        let r = weekly(1 << 6, "22:00", "02:00", berlin());
        // 2026-12-13 is a Sunday; Monday 01:00 Berlin is 00:00 UTC.
        assert!(r.current(utc("2026-12-14T00:00:00Z")).is_some());
        // Monday 22:00 is not a start day.
        assert!(r.current(utc("2026-12-14T21:30:00Z")).is_none());
        // Next start from Monday noon is the coming Sunday.
        let next = r.next_start(utc("2026-12-14T12:00:00Z")).unwrap();
        assert_eq!(next.starts, utc("2026-12-20T21:00:00Z"));
    }

    #[test]
    fn spring_forward_keeps_wall_clock_times() {
        // Berlin goes from 02:00 to 03:00 on 2027-03-28 (UTC+1 to UTC+2).
        let r = weekly(EVERY_DAY, "23:00", "07:00", berlin());
        let w = r.current(utc("2027-03-28T01:30:00Z")).unwrap();
        assert_eq!(w.starts, utc("2027-03-27T22:00:00Z")); // 23:00 at UTC+1
        assert_eq!(w.ends, utc("2027-03-28T05:00:00Z")); // 07:00 at UTC+2
        assert_eq!(w.ends - w.starts, TimeDelta::hours(7));
        // A start in the skipped hour moves forward by the gap.
        let r = weekly(EVERY_DAY, "02:30", "05:00", berlin());
        let w = r.current(utc("2027-03-28T01:45:00Z")).unwrap();
        assert_eq!(w.starts, utc("2027-03-28T01:30:00Z")); // 03:30 at UTC+2
        // A window inside the skipped hour moves forward with it.
        let r = weekly(EVERY_DAY, "02:10", "02:50", berlin());
        let w = r.current(utc("2027-03-28T01:20:00Z")).unwrap();
        assert_eq!(w.ends - w.starts, TimeDelta::minutes(40));
        // One whose start moves past its end is empty that night and skipped.
        let r = weekly(EVERY_DAY, "02:30", "03:00", berlin());
        let nights = r.windows(utc("2027-03-27T12:00:00Z"), utc("2027-03-28T12:00:00Z"));
        assert!(nights.is_empty(), "{nights:?}");
    }

    #[test]
    fn fall_back_takes_the_first_of_a_repeated_time() {
        // Berlin goes from 03:00 back to 02:00 on 2026-10-25 (UTC+2 to UTC+1).
        let r = weekly(EVERY_DAY, "23:00", "07:00", berlin());
        let w = r.current(utc("2026-10-25T01:30:00Z")).unwrap();
        assert_eq!(w.ends - w.starts, TimeDelta::hours(9));
        let r = weekly(EVERY_DAY, "02:30", "04:00", berlin());
        let w = r.current(utc("2026-10-25T00:45:00Z")).unwrap();
        assert_eq!(w.starts, utc("2026-10-25T00:30:00Z")); // the first 02:30, at UTC+2
    }

    #[test]
    fn one_off_switch() {
        let r = Rule::Once {
            starts: utc("2026-12-18T17:00:00Z"),
            ends: utc("2026-12-21T07:00:00Z"),
        };
        assert!(r.current(utc("2026-12-18T16:59:59Z")).is_none());
        assert!(r.current(utc("2026-12-19T00:00:00Z")).is_some());
        assert!(r.current(utc("2026-12-21T07:00:00Z")).is_none());
        assert_eq!(
            r.next_start(utc("2026-12-11T00:00:00Z")).unwrap().starts,
            utc("2026-12-18T17:00:00Z")
        );
        assert!(r.next_start(utc("2026-12-19T00:00:00Z")).is_none());
    }

    #[test]
    fn clashes() {
        let now = utc("2026-12-11T12:00:00Z");
        let night = weekly(EVERY_DAY, "23:00", "07:00", berlin());
        // Early morning on weekends overlaps the tail of the night.
        let morning = weekly(0b110_0000, "06:00", "10:00", berlin());
        let (_, at) = first_clash(&morning, &night, now).unwrap();
        assert_eq!(at, utc("2026-12-12T05:00:00Z")); // Saturday 06:00 Berlin
        // Back to back is not a clash.
        let day = weekly(EVERY_DAY, "07:00", "23:00", berlin());
        assert!(first_clash(&day, &night, now).is_none());
        assert!(first_clash(&night, &day, now).is_none());
        // A one-off over a weekend clashes with the nightly one on its first night.
        let sub = Rule::Once {
            starts: utc("2026-12-18T17:00:00Z"),
            ends: utc("2026-12-21T07:00:00Z"),
        };
        let (_, at) = first_clash(&sub, &night, now).unwrap();
        assert_eq!(at, utc("2026-12-18T22:00:00Z"));
        // Two one-offs that only touch don't clash.
        let after = Rule::Once {
            starts: utc("2026-12-21T07:00:00Z"),
            ends: utc("2026-12-22T07:00:00Z"),
        };
        assert!(first_clash(&sub, &after, now).is_none());
        // Different days of the week never meet.
        let mon = weekly(1, "10:00", "12:00", berlin());
        let tue = weekly(2, "10:00", "12:00", berlin());
        assert!(first_clash(&mon, &tue, now).is_none());
    }

    #[test]
    fn clashes_across_zones_in_the_weeks_the_clocks_differ() {
        // New York changes its clocks on 2027-03-14, Berlin on 2027-03-28: for two weeks the gap
        // is five hours, not six. 12:00-13:00 in New York then meets 17:30-18:00 in Berlin.
        let now = utc("2026-12-11T12:00:00Z");
        let ny = weekly(
            EVERY_DAY,
            "12:00",
            "13:00",
            zone("America/New_York").unwrap(),
        );
        let be = weekly(EVERY_DAY, "17:30", "18:00", berlin());
        let (_, at) = first_clash(&ny, &be, now).unwrap();
        assert_eq!(at, utc("2027-03-14T16:30:00Z"));
    }

    #[test]
    fn next_change_and_running() {
        let night = weekly(EVERY_DAY, "23:00", "07:00", berlin());
        let day = weekly(EVERY_DAY, "07:00", "09:00", berlin());
        let rules = [night, day];
        // In the night: the next change is the day rule starting as the night ends.
        let now = utc("2026-12-12T01:00:00Z");
        assert_eq!(running(&rules, now).map(|(i, _)| i), Some(0));
        assert_eq!(
            next_change(&rules, now),
            Some(Next {
                at: utc("2026-12-12T06:00:00Z"),
                starts: Some(1)
            })
        );
        // In the day window: it ends at 09:00 and nothing starts then.
        let now = utc("2026-12-12T07:00:00Z");
        assert_eq!(
            next_change(&rules, now),
            Some(Next {
                at: utc("2026-12-12T08:00:00Z"),
                starts: None
            })
        );
        // Between windows: the next start.
        let now = utc("2026-12-12T12:00:00Z");
        assert_eq!(running(&rules, now), None);
        assert_eq!(
            next_change(&rules, now),
            Some(Next {
                at: utc("2026-12-12T22:00:00Z"),
                starts: Some(0)
            })
        );
        assert_eq!(next_change(&[], now), None);
    }

    #[test]
    fn sentences() {
        let z = berlin();
        assert_eq!(
            sentence(&weekly(EVERY_DAY, "23:00", "07:00", z.clone()), "Night", &z),
            "Night, every day 23:00-07:00"
        );
        assert_eq!(days_text(0b001_1111), "on weekdays");
        assert_eq!(days_text(0b110_0000), "on weekends");
        assert_eq!(days_text(0b001_0101), "on Mon, Wed, Fri");
        let once = Rule::Once {
            starts: utc("2026-12-18T17:00:00Z"),
            ends: utc("2026-12-21T07:00:00Z"),
        };
        assert_eq!(
            sentence(&once, "Subathon", &z),
            "Subathon, 2026/12/18 18:00 until 2026/12/21 08:00"
        );
    }
}
