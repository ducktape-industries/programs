//! When something takes place, in the ways services write it, and whether that is still ahead.
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use crate::{When, moment};

const UTC: &str = "UTC";
const LONGEST: usize = 100;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn clock(at: DateTime) -> String {
    at.strftime("%Y-%m-%d %H:%M").to_string()
}

fn in_utc(ms: i64) -> Option<When> {
    let at = Timestamp::from_millisecond(ms).ok()?;
    Some(When {
        clock: clock(TimeZone::UTC.to_datetime(at)),
        zone: UTC.to_owned(),
        ..When::default()
    })
}

/// Whether a clock is said, and not a day alone.
fn has_a_clock(said: &str) -> bool {
    said.contains(':') || said.contains(['T', 't'])
}

/// The clock or the day that is written, in the zone whoever writes it means.
pub(crate) fn there(said: &str, zone: &str) -> Option<When> {
    let clock = match has_a_clock(said) {
        true => clock(said.parse::<DateTime>().ok()?),
        false => said.parse::<Date>().ok()?.to_string(),
    };
    Some(When {
        clock,
        zone: zone.to_owned(),
        ..When::default()
    })
}

/// None where nothing is said. What reads as no moment is kept as it is written.
pub(crate) fn read(said: &str) -> Option<When> {
    let said = said.trim();
    if said.is_empty() {
        return None;
    }
    let ms = moment::read(said).and_then(|ms| i64::try_from(ms).ok());
    let read = ms.and_then(in_utc).or_else(|| there(said, ""));
    Some(read.unwrap_or_else(|| When {
        clock: said.chars().take(LONGEST).collect(),
        ..When::default()
    }))
}

/// The moment (ms) a clock would say, were it one of UTC. None for what is no date.
fn as_utc(clock: &str) -> Option<i64> {
    let at = clock.parse::<DateTime>().ok()?;
    let at = TimeZone::UTC.to_timestamp(at).ok()?;
    Some(at.as_millisecond())
}

fn rule<'a>(when: &'a When, part: &str) -> Option<&'a str> {
    let mut parts = when.repeats.split(';');
    parts.find_map(|said| said.strip_prefix(part))
}

fn until(when: &When) -> Option<When> {
    there(rule(when, "UNTIL=")?.trim_end_matches('Z'), "")
}

/// The moment up to which it is known to be ahead (ms), whichever zone its clock is of: none where it is
/// not known to end, and the beginning of time where it is no date. What repeats so many times is known
/// to be ahead up to its first date alone, since the others are worked out nowhere here.
fn ahead_up_to(when: &When) -> Option<i64> {
    let last = match rule(when, "UNTIL=") {
        Some(_) => until(when),
        None if when.repeats.is_empty() || rule(when, "COUNT=").is_some() => there(&when.clock, ""),
        None => return None,
    };
    Some(last.and_then(|last| as_utc(&last.clock)).unwrap_or(0))
}

/// By when one thing of a calendar comes before another in it.
pub(crate) fn order(when: Option<&When>) -> i64 {
    when.map_or(0, |when| ahead_up_to(when).unwrap_or(i64::MAX))
}

/// Whether it takes place later than now wherever its clock is: no zone is further ahead than 14 hours.
pub(crate) fn is_surely_ahead(when: &When, now: u64) -> bool {
    let furthest_ahead = match when.zone.as_str() {
        UTC => 0.hours(),
        _ => 14.hours(),
    };
    let now = i64::try_from(now).ok().map(Timestamp::from_millisecond);
    let Some(Ok(now)) = now else {
        return false;
    };
    let as_far = now.checked_add(furthest_ahead).unwrap_or(Timestamp::MAX);
    ahead_up_to(when).is_none_or(|last| last > as_far.as_millisecond())
}

/// How long a rule goes on at most that names how many times (ms), where each day or week of it is sure
/// to have a date. Any other may pass some over and go on for longer, by days nobody works out here: a
/// weekend, or a month without a 31st.
fn goes_on_for(when: &When) -> Option<i64> {
    let number = |part: &str| rule(when, part)?.parse::<u32>().ok();
    let days = match rule(when, "FREQ=")? {
        "DAILY" => 1,
        "WEEKLY" => 7,
        _ => return None,
    };
    let passes_over =
        |said: &str| said.starts_with("BY") && !(days == 7 && said.starts_with("BYDAY="));
    if when.repeats.split(';').any(passes_over) {
        return None;
    }
    let every = i64::from(number("INTERVAL=").unwrap_or(1));
    let times = i64::from(number("COUNT=")?);
    Some(times.saturating_mul(every).saturating_mul(days * DAY))
}

/// When this clock or this day has gone by (ms), were it one of UTC.
fn gone_by(clock: &str) -> Option<i64> {
    let long = match has_a_clock(clock) {
        true => 0,
        false => DAY,
    };
    Some(as_utc(clock)?.saturating_add(long))
}

/// Where something goes among all that is still to come: by its date, and after what has one, what
/// repeats. None for what has no date, and for what began, or was due, whichever zone its clock is of:
/// none is further behind than 12 hours.
pub(crate) fn to_come(when: &When, now: u64) -> Option<(bool, u64)> {
    let first = as_utc(&when.clock)?;
    let repeats = !when.repeats.is_empty();
    let last = match until(when) {
        Some(until) => gone_by(&until.clock),
        None if repeats => goes_on_for(when).map(|long| first.saturating_add(long)),
        None => gone_by(&when.clock),
    };
    let furthest_behind = match when.zone.as_str() {
        UTC => 0,
        _ => 12 * HOUR,
    };
    let now = i64::try_from(now).unwrap_or(i64::MAX);
    let has_gone_by = last.is_some_and(|last| last.saturating_add(furthest_behind) <= now);
    (!has_gone_by).then(|| (repeats, u64::try_from(first).unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2027-01-07 05:00 in UTC.
    const NOW: u64 = 1_799_298_000_000;

    fn said(when: &str) -> String {
        read(when).unwrap().to_string()
    }

    #[test]
    fn each_way_of_writing_a_moment_comes_to_a_clock_and_its_zone() {
        let same = [
            "2027-01-07T18:00:00+13:00",
            "20270107T050000Z",
            "1799298000",
            "1799298000000",
        ];
        for when in same {
            assert_eq!(said(when), "2027-01-07 05:00 UTC", "{when}");
        }
        assert_eq!(said("2027-01-07T18:00"), "2027-01-07 18:00");
        assert_eq!(said("2027-01-07"), "2027-01-07");
        assert_eq!(said("20270107"), "2027-01-07");
        assert_eq!(said("soon"), "soon");
        assert_eq!(read(" "), None);
    }

    #[test]
    fn a_clock_is_ahead_where_it_is_so_in_every_zone_it_may_be_of() {
        let ahead = |clock: &str, zone: &str| {
            let when = there(clock, zone).unwrap();
            is_surely_ahead(&when, NOW)
        };
        assert!(ahead("2027-01-07T05:01", UTC));
        assert!(!ahead("2027-01-07T05:00", UTC));
        assert!(!ahead("2027-01-07T18:00", "Pacific/Auckland"));
        assert!(ahead("2027-01-07T19:01", "Pacific/Auckland"));
        assert!(!ahead("2027-01-07", ""));
        assert!(ahead("2027-01-08", ""));
        assert!(!is_surely_ahead(&read("soon").unwrap(), NOW));
    }

    #[test]
    fn what_repeats_is_ahead_until_its_rule_ends() {
        let by = |repeats: &str| When {
            repeats: repeats.to_owned(),
            ..there("20230109T100000", "Pacific/Auckland").unwrap()
        };
        assert!(is_surely_ahead(&by("FREQ=WEEKLY;BYDAY=MO"), NOW));
        assert!(is_surely_ahead(
            &by("FREQ=WEEKLY;UNTIL=20280101T000000Z"),
            NOW
        ));
        assert!(!is_surely_ahead(&by("FREQ=WEEKLY;UNTIL=20240101"), NOW));
        let three_times = by("FREQ=DAILY;COUNT=3");
        assert!(!is_surely_ahead(&three_times, NOW));
        let not_begun = When {
            clock: "2027-02-01 10:00".to_owned(),
            ..three_times
        };
        assert!(is_surely_ahead(&not_begun, NOW));
    }

    #[test]
    fn what_is_to_come_is_in_order_and_goes_once_its_date_has_gone_by_in_every_zone() {
        let at = |clock: &str, zone: &str, repeats: &str| When {
            repeats: repeats.to_owned(),
            ..there(clock, zone).unwrap()
        };
        let place = |when: When| to_come(&when, NOW).map(|(repeats, _)| repeats);
        for (clock, zone) in [
            ("2027-01-07T05:01", UTC),
            ("2027-01-06T18:00", "America/Los_Angeles"),
            ("2027-01-06", ""),
            ("2027-01-07", ""),
        ] {
            assert_eq!(place(at(clock, zone, "")), Some(false), "{clock}");
        }
        for (clock, zone) in [
            ("2027-01-07T05:00", UTC),
            ("2027-01-06T17:00", "America/Los_Angeles"),
            ("2027-01-05", ""),
        ] {
            assert_eq!(place(at(clock, zone, "")), None, "{clock}");
        }
        assert_eq!(to_come(&read("soon").unwrap(), NOW), None);

        for (rule, is_to_come) in [
            ("FREQ=WEEKLY;BYDAY=MO", true),
            ("FREQ=WEEKLY;UNTIL=20270106", true),
            ("FREQ=WEEKLY;UNTIL=20270105", false),
            ("FREQ=WEEKLY;INTERVAL=2;COUNT=3", true),
            ("FREQ=WEEKLY;COUNT=3", false),
            ("FREQ=DAILY;COUNT=40", true),
            ("FREQ=WEEKLY;INTERVAL=4294967295;COUNT=4294967295", true),
            ("FREQ=WEEKLY;WKST=SU;COUNT=9;BYDAY=TU,TH", true),
            ("FREQ=WEEKLY;WKST=SU;COUNT=4;BYDAY=TU,TH", false),
            ("FREQ=WEEKLY;BYMONTH=1,2;COUNT=3", true),
        ] {
            let place = place(at("20261207T100000", "", rule));
            assert_eq!(place, is_to_come.then_some(true), "{rule}");
        }
        for (first, rule) in [
            (
                "20261207T100000",
                "FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=30",
            ),
            ("20251031T100000", "FREQ=MONTHLY;COUNT=12"),
            ("20160229T100000", "FREQ=YEARLY;COUNT=4"),
        ] {
            assert_eq!(place(at(first, "", rule)), Some(true), "{rule}");
        }
        let soon = to_come(&at("2027-01-08", "", ""), NOW);
        let later = to_come(&at("2027-01-08T09:00", "", ""), NOW);
        let birthday = to_come(&at("1960-02-01", "", "FREQ=YEARLY"), NOW);
        assert!(soon < later && later < birthday);
    }
}
