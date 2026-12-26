//! The block clock as a model reads and writes it: a moment in UTC, alone or as the last key of a
//! message's first line, and one it names in any zone.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, invalid};
use chrono::{DateTime, FixedOffset, SecondsFormat, TimeDelta, TimeZone, Utc};
use serde_json::Value;

const DAY: i64 = 86_400_000;

const YEAR: u64 = 365 * 86_400_000;

// a smaller number, before the year 2001, counts something else
const COUNTS_MILLISECONDS: u64 = 1_000_000_000_000;

// a page of rows has so many that saying each again would drown them
const SAID_AGAIN: usize = 12;

pub(crate) fn utc(time: u64) -> String {
    there(time, Utc)
}

pub(crate) fn there<Zone: TimeZone>(time: u64, zone: Zone) -> String {
    i64::try_from(time)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .map_or_else(
            || format!("{time} ms"),
            |moment| {
                let there = moment.with_timezone(&zone);
                there.to_rfc3339_opts(SecondsFormat::Secs, true)
            },
        )
}

/// The moments a reply answers as milliseconds, by that number, for a model to read: it gets the hour
/// wrong when it works one out itself. No shape says which number is a moment, so one within a year
/// of the block's time either way is taken for it.
pub(crate) fn moments(ctx: &QueryCtx, reply: &Value) -> Option<BTreeMap<String, String>> {
    let now = ctx.env().time;
    let mut found = BTreeMap::new();
    let mut left = vec![reply];
    while let Some(value) = left.pop() {
        match value {
            Value::Array(items) => left.extend(items),
            Value::Object(fields) => left.extend(fields.values()),
            Value::Number(number) => {
                let near = |time: &u64| *time > COUNTS_MILLISECONDS && time.abs_diff(now) < YEAR;
                if let Some(time) = number.as_u64().filter(near) {
                    found.insert(time.to_string(), utc(time));
                }
            }
            _ => {}
        }
    }
    (1..=SAID_AGAIN).contains(&found.len()).then_some(found)
}

/// Which day a moment to come falls on in a zone, counted from the day it is there now.
pub(crate) fn day(time: u64, now: u64, zone: FixedOffset) -> String {
    let since_1970 = |time: u64| {
        let there = i64::try_from(time).unwrap_or(i64::MAX);
        let there = there.saturating_add(i64::from(zone.local_minus_utc()) * 1000);
        there.div_euclid(DAY)
    };
    match since_1970(time) - since_1970(now) {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        days => format!("in {days} days"),
    }
}

pub(crate) fn span(millis: u64) -> String {
    let minutes = millis / 60_000;
    let (days, hours) = (minutes / 1_440, minutes / 60 % 24);
    format!("{days}d {hours}h {}m", minutes % 60)
}

/// A span in the one unit that shows at once whether it is seconds or days.
pub(crate) fn roughly(millis: u64) -> String {
    let seconds = millis.div_ceil(1_000);
    let units = [(86_400, "days"), (3_600, "hours"), (60, "minutes")];
    let fits = units.into_iter().find(|(unit, _)| seconds >= 2 * unit);
    match fits {
        Some((unit, name)) => format!("{} {name}", seconds / unit),
        None if seconds == 1 => "1 second".to_owned(),
        None => format!("{seconds} seconds"),
    }
}

pub(crate) fn dated(said: &str, time: u64) -> String {
    let (keys, words) = said.split_at(said.find('\n').unwrap_or(said.len()));
    format!("{keys} time={}{words}", utc(time))
}

/// A moment to come and the zone it was named in, where its date is read.
pub(crate) fn ahead(ctx: &ExecCtx, named: &str) -> Result<(u64, FixedOffset), Error> {
    let now = ctx.env().time;
    let moment = DateTime::parse_from_rfc3339(named).map_err(|_| {
        invalid(format!(
            "{named:?} is no time: write its date, its time of day and how far its zone is from UTC, as in 2027-01-04T09:00:00+09:00. It is {} now",
            utc(now)
        ))
    })?;
    match u64::try_from(moment.timestamp_millis()) {
        Ok(time) if time > now => Ok((time, *moment.offset())),
        Ok(_) | Err(_) => {
            let zone = *moment.offset();
            let over = i64::try_from(now).unwrap_or(i64::MAX) - moment.timestamp_millis();
            let next = moment + TimeDelta::milliseconds((over / DAY + 1) * DAY);
            Err(invalid(format!(
                "{named} is over: it is {} now, and that hour comes next at {}. The date there need not be the one in UTC",
                there(now, zone),
                next.to_rfc3339_opts(SecondsFormat::Secs, true)
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::program::MockHost;
    use serde_json::json;

    #[test]
    fn a_number_near_the_blocks_time_is_said_as_the_moment_it_is() {
        let host = MockHost::default();
        let mut env = MockHost::env(crate::PROGRAM);
        env.time = 1_798_228_200_000;
        let ctx = host.exec(env);
        let refills = json!({ "windows": [{ "reset": 1_798_318_800_000_u64, "used": 130_000 }], "bytes": 1_200_000_000_000_u64 });
        let said = [(
            "1798318800000".to_owned(),
            "2026-12-26T21:00:00Z".to_owned(),
        )];
        assert_eq!(moments(&ctx, &refills), Some(BTreeMap::from(said)));
        assert_eq!(moments(&ctx, &json!({ "used": 130_000 })), None);
        let page: Vec<u64> = (0..13).map(|row| 1_798_318_800_000 + row).collect();
        assert_eq!(moments(&ctx, &json!(page)), None, "a page of rows is not");
    }

    #[test]
    fn a_span_is_said_in_the_unit_it_is_long_in() {
        let said = [1_000, 2_000, 119_000, 120_000, 7_200_000, 172_800_000].map(roughly);
        let units = [
            "1 second",
            "2 seconds",
            "119 seconds",
            "2 minutes",
            "2 hours",
            "2 days",
        ];
        assert_eq!(said, units);
    }

    #[test]
    fn a_day_is_counted_where_its_moment_was_named() {
        let seoul = FixedOffset::east_opt(9 * 3600).unwrap();
        // 04:53 on the 26th there, while UTC still has the 25th
        let now = 1_798_228_380_000;
        let nine = 1_798_243_200_000;
        assert_eq!(there(nine, seoul), "2026-12-26T09:00:00+09:00");
        assert_eq!(day(nine, now, seoul), "today");
        let utc = FixedOffset::east_opt(0).unwrap();
        assert_eq!(day(nine, now, utc), "tomorrow");
    }
}
