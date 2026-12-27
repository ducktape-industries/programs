//! The rule a repeating event falls by (RFC 5545's RRULE): whether it falls on a day is asked of the
//! day itself, so its dates are found by going from day to day.
use feeds::Clock;

use crate::moments::clock_run_together;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Each {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Rule {
    each: Each,
    interval: i64,
    /// The last clock it may fall on, in the event's own zone, and how often it falls in all.
    until: Option<Clock>,
    until_is_in_utc: bool,
    count: Option<u64>,
    /// Which weekday, Monday being 0, and the how manieth of it, 0 for every one.
    weekdays: Vec<(i64, i64)>,
    month_days: Vec<i64>,
    months: Vec<u8>,
    week_begins: i64,
}

const WEEKDAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

fn weekday(name: &str) -> Option<i64> {
    let place = WEEKDAYS.iter().position(|weekday| *weekday == name)?;
    i64::try_from(place).ok()
}

fn all<T>(list: &str, read: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
    list.split(',').map(|one| read(one.trim())).collect()
}

fn nth_weekday(text: &str) -> Option<(i64, i64)> {
    let (nth, name) = text.split_at_checked(text.len().checked_sub(2)?)?;
    let nth = match nth {
        "" => 0,
        nth => nth.trim_start_matches('+').parse().ok()?,
    };
    Some((weekday(name)?, nth))
}

impl Rule {
    /// A rule as a calendar writes it, or none where it has a part this does not know.
    pub(crate) fn read(text: &str) -> Option<Rule> {
        let mut rule = Rule {
            each: Each::Day,
            interval: 1,
            until: None,
            until_is_in_utc: false,
            count: None,
            weekdays: Vec::new(),
            month_days: Vec::new(),
            months: Vec::new(),
            week_begins: 0,
        };
        let parts = text.split(';').filter(|part| !part.trim().is_empty());
        for part in parts {
            let (name, said) = part.split_once('=')?;
            match name.trim() {
                "FREQ" => {
                    rule.each = match said {
                        "DAILY" => Each::Day,
                        "WEEKLY" => Each::Week,
                        "MONTHLY" => Each::Month,
                        "YEARLY" => Each::Year,
                        _ => return None,
                    }
                }
                "INTERVAL" => rule.interval = said.parse().ok().filter(|every| *every > 0)?,
                "COUNT" => rule.count = Some(said.parse().ok()?),
                "UNTIL" => {
                    let (until, rest) = clock_run_together(said)?;
                    (rule.until, rule.until_is_in_utc) = (Some(until), rest == "Z");
                }
                "BYDAY" => rule.weekdays = all(said, nth_weekday)?,
                "BYMONTHDAY" => rule.month_days = all(said, |day| day.parse().ok())?,
                "BYMONTH" => rule.months = all(said, |month| month.parse().ok())?,
                "WKST" => rule.week_begins = weekday(said)?,
                _ => return None,
            }
        }
        let is_the_nth_of_a_year = rule.each == Each::Year
            && rule.months.is_empty()
            && rule.weekdays.iter().any(|(_, nth)| *nth != 0);
        (!is_the_nth_of_a_year).then_some(rule)
    }

    /// The rule by the clocks of a zone `ahead` of UTC by so many minutes.
    pub(crate) fn there(self, ahead: impl Fn(Clock) -> Option<i64>) -> Rule {
        let until = self.until.filter(|_| self.until_is_in_utc);
        let moved = until.and_then(|until| {
            let there = until.as_utc() + ahead(until)? * 60_000;
            Some(Clock::at(u64::try_from(there).ok()?))
        });
        Rule {
            until: moved.or(self.until),
            until_is_in_utc: false,
            ..self
        }
    }

    /// Whether it still falls at a clock after so many times.
    pub(crate) fn goes_on(&self, clock: Clock, fell: u64) -> bool {
        let is_within = self.until.is_none_or(|until| match until.time {
            Some(_) => clock <= until,
            None => clock.days() <= until.days(),
        });
        let has_more = self.count.is_none_or(|count| fell < count);
        is_within && has_more
    }

    pub(crate) fn falls_on(&self, start: Clock, day: Clock) -> bool {
        let (from, on) = (start.days(), day.days());
        let weekday = (on + 3).rem_euclid(7);
        let in_a_month = self.months.is_empty() || self.months.contains(&day.month);
        let on_a_weekday = self.weekdays.is_empty() || self.is_a_weekday(day, weekday);
        let on_a_month_day = self.month_days.is_empty() || self.is_a_month_day(day);
        let is_named = in_a_month && on_a_weekday && on_a_month_day;
        let names_a_day = !self.weekdays.is_empty() || !self.month_days.is_empty();
        let same_weekday = (from + 3).rem_euclid(7) == weekday;
        let same_day = day.day == start.day;
        let (apart, by_itself) = match self.each {
            Each::Day => (on - from, true),
            Each::Week => (self.week(on) - self.week(from), same_weekday),
            Each::Month => (month_number(day) - month_number(start), same_day),
            Each::Year => {
                let same_month = !self.months.is_empty() || day.month == start.month;
                let years = i64::from(day.year) - i64::from(start.year);
                (years, same_month && same_day)
            }
        };
        let is_its_turn = apart >= 0 && apart % self.interval == 0;
        let falls = names_a_day || by_itself;
        is_its_turn && is_named && falls
    }

    fn week(&self, day: i64) -> i64 {
        (day + 3 - self.week_begins).div_euclid(7)
    }

    fn is_a_weekday(&self, day: Clock, weekday: i64) -> bool {
        let (of_the_month, last) = (i64::from(day.day), last_of_its_month(day));
        let nth = (of_the_month - 1) / 7 + 1;
        let nth_from_the_end = -((last - of_the_month) / 7 + 1);
        let mut weekdays = self.weekdays.iter();
        weekdays.any(|(named, which)| {
            let is_that_one = *which == 0 || *which == nth || *which == nth_from_the_end;
            *named == weekday && is_that_one
        })
    }

    fn is_a_month_day(&self, day: Clock) -> bool {
        let of_the_month = i64::from(day.day);
        let from_the_end = of_the_month - last_of_its_month(day) - 1;
        let mut named = self.month_days.iter();
        named.any(|named| *named == of_the_month || *named == from_the_end)
    }
}

fn month_number(day: Clock) -> i64 {
    i64::from(day.year) * 12 + i64::from(day.month)
}

fn last_of_its_month(day: Clock) -> i64 {
    let (year, month) = match day.month {
        12 => (day.year + 1, 1),
        month => (day.year, month + 1),
    };
    feeds::when::days_to(year, month, 1) - feeds::when::days_to(day.year, day.month, 1)
}
