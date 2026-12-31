//! The rule something takes place again by, as calendars write it (RFC 5545, `RRULE`), but for the parts
//! that count by weeks of the year, days of the year or anything shorter than a day.
use std::collections::BTreeSet;
use std::str::FromStr;

use jiff::civil::{Date, Weekday};

use crate::{Clock, Unread};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Often {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// A day of the week: every one there is, or the nth of its month, from the end where negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct On {
    pub nth: Option<i8>,
    pub day: Weekday,
}

/// The last moment something may start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Until {
    pub at: Clock,
    /// Whether that clock is of UTC, not of the zone the thing is in.
    pub in_utc: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub often: Often,
    /// Every so many days, weeks, months or years.
    pub every: u32,
    pub on: Vec<On>,
    /// Days of the month, from its end where negative.
    pub days: Vec<i8>,
    pub months: Vec<i8>,
    /// Which of the days a week, month or year comes to are meant, from the last where negative.
    pub picks: Vec<i16>,
    pub week_starts: Weekday,
    pub times: Option<u32>,
    pub until: Option<Until>,
}

const OFTEN: &str = "FREQ is DAILY, WEEKLY, MONTHLY or YEARLY";
const NUMBER: &str = "it takes a whole number from 1 on";
const ON: &str = "BYDAY takes MO, TU, WE, TH, FR, SA and SU, and in a month 1MO for the first Monday and \
                  -1FR for the last Friday";
const NTH: &str = "a weekday with a number, such as 1MO, is counted in a month: with FREQ=MONTHLY, or \
                   with FREQ=YEARLY and BYMONTH";
const DAYS: &str =
    "BYMONTHDAY takes days of the month, 1 to 31, or -1 for its last, and not in a week";
const MONTHS: &str = "BYMONTH takes months, 1 to 12";
const PICKS: &str = "BYSETPOS takes 1 for the first of the days, or -1 for the last";
const UNTIL: &str = "UNTIL takes a date, 20270601, or a moment of UTC, 20270601T000000Z";
const PARTS: &str = "a rule is made of FREQ, INTERVAL, BYDAY, BYMONTHDAY, BYMONTH, BYSETPOS, WKST, and \
                     COUNT or UNTIL, with ; between them";

fn weekday(said: &str) -> Option<Weekday> {
    Some(match said {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}

impl On {
    fn read(said: &str) -> Option<On> {
        let at = said.len().checked_sub(2)?;
        let (nth, day) = said.split_at_checked(at)?;
        let nth = match nth {
            "" => None,
            nth => Some(nth.parse::<i8>().ok().filter(|nth| within(*nth, 5))?),
        };
        Some(On {
            nth,
            day: weekday(day)?,
        })
    }
}

/// Whether a place counted from the start, or from the end where negative, is one of so many.
fn within<N: Into<i64>>(place: N, of: i64) -> bool {
    let place = place.into();
    place != 0 && place.abs() <= of
}

/// The parts of a list, each once.
fn each<T: PartialEq>(said: &str, read: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    let mut parts = Vec::new();
    for part in said.split(',') {
        let part = read(part)?;
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
    Some(parts)
}

fn numbers<N: FromStr + PartialEq + Copy + Into<i64>>(said: &str, of: i64) -> Option<Vec<N>> {
    each(said, |one| {
        one.parse::<N>().ok().filter(|place| within(*place, of))
    })
}

/// A rule as it goes on from its nth time, the first being 0: one that ends after so many times has as many
/// fewer left.
pub fn goes_on_from(said: &str, n: u32) -> String {
    let said = said.strip_prefix("RRULE:").unwrap_or(said);
    let part = |part: &str| {
        let times = part.strip_prefix("COUNT=");
        match times.and_then(|times| times.parse::<u32>().ok()) {
            Some(times) => format!("COUNT={}", times.saturating_sub(n).max(1)),
            None => part.to_owned(),
        }
    };
    said.split(';').map(part).collect::<Vec<_>>().join(";")
}

fn until(said: &str) -> Option<Until> {
    let (clock, in_utc) = match said.strip_suffix('Z') {
        Some(clock) => (clock, true),
        None => (said, false),
    };
    let at = Clock::read(clock).ok()?;
    Some(Until { at, in_utc })
}

impl Rule {
    /// Refuses what it doesn't know by its name, since what is left out of a rule changes its days.
    pub fn read(said: &str) -> Result<Rule, Unread> {
        let mut often = None;
        let mut rule = Rule {
            often: Often::Daily,
            every: 1,
            on: Vec::new(),
            days: Vec::new(),
            months: Vec::new(),
            picks: Vec::new(),
            week_starts: Weekday::Monday,
            times: None,
            until: None,
        };
        let body = said.strip_prefix("RRULE:").unwrap_or(said);
        for part in body.split(';').filter(|part| !part.is_empty()) {
            let refused = |takes| {
                move || Unread::Rule {
                    part: part.to_owned(),
                    takes,
                }
            };
            let (name, value) = part.split_once('=').ok_or_else(refused(PARTS))?;
            let whole = || value.parse::<u32>().ok().filter(|number| *number > 0);
            match name {
                "FREQ" => {
                    often = Some(match value {
                        "DAILY" => Often::Daily,
                        "WEEKLY" => Often::Weekly,
                        "MONTHLY" => Often::Monthly,
                        "YEARLY" => Often::Yearly,
                        _ => return Err(refused(OFTEN)()),
                    });
                }
                "INTERVAL" => rule.every = whole().ok_or_else(refused(NUMBER))?,
                "COUNT" => rule.times = Some(whole().ok_or_else(refused(NUMBER))?),
                "UNTIL" => rule.until = Some(until(value).ok_or_else(refused(UNTIL))?),
                "BYDAY" => rule.on = each(value, On::read).ok_or_else(refused(ON))?,
                "BYMONTHDAY" => rule.days = numbers(value, 31).ok_or_else(refused(DAYS))?,
                "BYMONTH" => {
                    let months = numbers::<i8>(value, 12).ok_or_else(refused(MONTHS))?;
                    if months.iter().any(|month| *month < 0) {
                        return Err(refused(MONTHS)());
                    }
                    rule.months = months;
                }
                "BYSETPOS" => rule.picks = numbers(value, 366).ok_or_else(refused(PICKS))?,
                "WKST" => rule.week_starts = weekday(value).ok_or_else(refused(ON))?,
                _ => return Err(refused(PARTS)()),
            }
        }
        let refused = |takes| Unread::Rule {
            part: said.to_owned(),
            takes,
        };
        rule.often = often.ok_or_else(|| refused(OFTEN))?;
        let counts_weekdays = rule.on.iter().any(|on| on.nth.is_some());
        match rule.often {
            Often::Weekly if !rule.days.is_empty() => Err(refused(DAYS)),
            Often::Daily | Often::Weekly if counts_weekdays => Err(refused(NTH)),
            Often::Yearly if counts_weekdays && rule.months.is_empty() => Err(refused(NTH)),
            _ if rule.times.is_some() && rule.until.is_some() => Err(refused(PARTS)),
            _ => Ok(rule),
        }
    }

    /// Whether both name the same days, whenever they end.
    pub(crate) fn is_the_pattern_of(&self, other: &Rule) -> bool {
        let endless = |rule: &Rule| Rule {
            times: None,
            until: None,
            ..rule.clone()
        };
        endless(self) == endless(other)
    }

    /// How many times it takes place in every one of its days, weeks, months or years, by the day of its
    /// first. None where one may have more than another, as of its 31sts or its Mondays.
    pub(crate) fn times_a_period(&self, first: Date) -> Option<usize> {
        let picks = !self.picks.is_empty() | (!self.on.is_empty() & !self.days.is_empty());
        if picks {
            return None;
        }
        let implied = [first.day()];
        let days = match self.days.as_slice() {
            [] => &implied,
            days => days,
        };
        let a_month = match self.on.is_empty() {
            true => all_there_are(days.iter().copied(), LEAST_DAYS),
            false => {
                let nths: Option<Vec<i8>> = self.on.iter().map(|on| on.nth).collect();
                let there = nths.and_then(|nths| all_there_are(nths.into_iter(), LEAST_WEEKS));
                there.map(|_| distinct(self.on.iter().map(|on| (on.nth, on.day as u8))))
            }
        };
        match self.often {
            Often::Daily => {
                let is_plain = self.on.is_empty() & self.days.is_empty() & self.months.is_empty();
                is_plain.then_some(1)
            }
            Often::Weekly if self.months.is_empty() => {
                Some(distinct(self.on.iter().map(|on| on.day as u8)).max(1))
            }
            Often::Weekly => None,
            Often::Monthly => a_month.filter(|_| self.months.is_empty()),
            Often::Yearly => {
                let is_once = self.months.is_empty() & self.days.is_empty();
                let months = match self.months.is_empty() {
                    true if is_once => 1,
                    true => 12,
                    false => distinct(self.months.iter().copied()),
                };
                Some(a_month? * months)
            }
        }
    }

    /// Which day, week, month or year a day is in, counted from any one of them.
    pub(crate) fn period_of(&self, day: Date) -> i64 {
        let since = |day: Date| {
            let from = Date::constant(1970, 1, 1);
            from.until(day).map_or(0, |span| i64::from(span.get_days()))
        };
        match self.often {
            Often::Daily => since(day),
            Often::Weekly => {
                let into = day.weekday().since(self.week_starts);
                (since(day) - i64::from(into)).div_euclid(7)
            }
            Often::Monthly => i64::from(day.year()) * 12 + i64::from(day.month()),
            Often::Yearly => i64::from(day.year()),
        }
    }
}

/// The days every month has, and how often it has every weekday at the least.
const LEAST_DAYS: i8 = 28;
const LEAST_WEEKS: i8 = 4;

fn distinct<T: Ord>(of: impl Iterator<Item = T>) -> usize {
    of.collect::<BTreeSet<T>>().len()
}

/// How many places these are, all from the start of a month or all from its end, where every month has
/// each of them.
fn all_there_are(places: impl Iterator<Item = i8>, at_least: i8) -> Option<usize> {
    let places: BTreeSet<i8> = places.collect();
    let from_the_start = places.iter().all(|place| (1..=at_least).contains(place));
    let from_the_end = places.iter().all(|place| (-at_least..=-1).contains(place));
    (from_the_start | from_the_end).then_some(places.len())
}
