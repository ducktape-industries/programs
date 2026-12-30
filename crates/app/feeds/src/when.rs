//! When something takes place, in the ways services write it, and whether that is still ahead.
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

use crate::{When, moment};

const UTC: &str = "UTC";
const LONGEST: usize = 100;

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

/// The moment up to which it is known to be ahead (ms), whichever zone its clock is of: none where it is
/// not known to end, and the beginning of time where it is no date. What repeats so many times is known
/// to be ahead up to its first date alone, since the others are worked out nowhere here.
fn ahead_up_to(when: &When) -> Option<i64> {
    let rule = |name: &str| {
        when.repeats
            .split(';')
            .find_map(|part| part.strip_prefix(name))
    };
    let last = match rule("UNTIL=") {
        Some(until) => there(until.trim_end_matches('Z'), ""),
        None if when.repeats.is_empty() || rule("COUNT=").is_some() => there(&when.clock, ""),
        None => return None,
    };
    let last = last.and_then(|when| when.clock.parse::<DateTime>().ok());
    let last = last.and_then(|last| TimeZone::UTC.to_timestamp(last).ok());
    Some(last.map_or(0, Timestamp::as_millisecond))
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
}
