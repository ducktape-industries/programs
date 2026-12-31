//! How a day the calendar answers is said: `Fri 5 Feb, 10 AM`.
use view::design;

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// A clock as it is written, `2027-02-04 15:00` or `2027-02-04`, as the moment that reads so on the
/// reader's clock, and whether it says more than its day.
fn as_the_readers(clock: &str) -> Option<(u64, bool)> {
    let (day, at) = match clock.split_once(' ') {
        Some((day, at)) => (day, Some(at)),
        None => (clock, None),
    };
    let mut parts = day.split('-').map(str::parse::<i64>);
    let mut part = || parts.next()?.ok();
    let days = design::days_since_1970(part()?, part()?, part()?);
    let minutes = match at {
        Some(at) => {
            let (hour, minute) = at.split_once(':')?;
            hour.parse::<i64>().ok()? * 60 + minute.parse::<i64>().ok()?
        }
        None => 0,
    };
    let there = u64::try_from(days * DAY + minutes * MINUTE).ok()?;
    let ahead = design::local(there) as i64 - there as i64;
    Some((there.saturating_add_signed(-ahead), at.is_some()))
}

fn weekday(moment: u64) -> &'static str {
    let first_was_a_thursday = 3;
    match (design::local(moment) / DAY as u64 + first_was_a_thursday) % 7 {
        0 => say!(mon),
        1 => say!(tue),
        2 => say!(wed),
        3 => say!(thu),
        4 => say!(fri),
        5 => say!(sat),
        _ => say!(sun),
    }
}

/// When it begins, as it is kept, with the place whose clock that is where the reader's reads otherwise
/// at `from`. As it is written where it reads as no clock.
pub(crate) fn when(starts: &str, zone: Option<&str>, from: u64) -> String {
    let Some((moment, has_a_clock)) = as_the_readers(starts) else {
        return starts.to_owned();
    };
    let weekday = weekday(moment);
    let day = say!(weekday_day, weekday, day = design::day_and_month(moment));
    if !has_a_clock {
        return day;
    }
    let when = say!(day_clock, day, clock = design::hour(moment));
    match zone.filter(|_| moment != from) {
        Some(zone) => {
            let place = zone.rsplit('/').next().unwrap_or(zone);
            say!(when_in_place, when, place = place.replace('_', " "))
        }
        None => when,
    }
}
