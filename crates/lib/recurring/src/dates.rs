//! The days a rule comes to, in order, each with how many came before it. Where every day, week or month
//! has as many of them, those before a day are counted and not gone through.
use std::vec::IntoIter;

use jiff::ToSpan;
use jiff::civil::Date;

use crate::rule::{Often, On, Rule};

/// How many days, weeks, months or years on end a rule may come to no day before it is taken to come to
/// none any more, as the 30th of February is. The longest wait of one that goes on is the 29th of February
/// on a weekday every few years.
const EMPTY_ON_END: u32 = 1_000;

pub(crate) struct Dates<'a> {
    rule: &'a Rule,
    start: Date,
    /// The day, week, month or year after the one whose days are held, counted from the start's.
    period: u32,
    held: IntoIter<Date>,
    n: u32,
}

fn days_later(date: Date, days: i64) -> Option<Date> {
    date.checked_add(days.days()).ok()
}

fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |span| i64::from(span.get_days()))
}

fn in_month(year: i16, month: i8, day: i8) -> Option<Date> {
    let first = Date::new(year, month, 1).ok()?;
    let day = match day < 0 {
        true => first.days_in_month() + 1 + day,
        false => day,
    };
    Date::new(year, month, day).ok()
}

fn weekdays_in_month(year: i16, month: i8, on: On) -> Vec<Date> {
    let Ok(first) = Date::new(year, month, 1) else {
        return Vec::new();
    };
    let nth = |nth: i8| first.nth_weekday_of_month(nth, on.day).ok();
    match on.nth {
        Some(one) => nth(one).into_iter().collect(),
        None => (1..=5).filter_map(nth).collect(),
    }
}

fn picked(days: Vec<Date>, picks: &[i16]) -> Vec<Date> {
    if picks.is_empty() {
        return days;
    }
    let is_picked = |place: usize| {
        let from_start = i16::try_from(place + 1).unwrap_or(i16::MAX);
        let from_end = i16::try_from(days.len() - place).unwrap_or(i16::MAX);
        picks.contains(&from_start) || picks.contains(&-from_end)
    };
    let places = days.iter().enumerate();
    let kept = places.filter(|(place, _)| is_picked(*place));
    kept.map(|(_, day)| *day).collect()
}

impl Rule {
    fn takes_month(&self, day: Date) -> bool {
        self.months.is_empty() || self.months.contains(&day.month())
    }

    fn days_of_month(&self, start: Date, year: i16, month: i8) -> Vec<Date> {
        let by_number = || {
            let days = self.days.iter();
            days.filter_map(|day| in_month(year, month, *day))
        };
        let by_weekday = || {
            let on = self.on.iter();
            on.flat_map(|on| weekdays_in_month(year, month, *on))
        };
        match (self.days.is_empty(), self.on.is_empty()) {
            (true, true) => in_month(year, month, start.day()).into_iter().collect(),
            (false, true) => by_number().collect(),
            (true, false) => by_weekday().collect(),
            (false, false) => {
                let both: Vec<Date> = by_weekday().collect();
                by_number().filter(|day| both.contains(day)).collect()
            }
        }
    }

    /// The days of one day, week, month or year from the start's on. None past the last year there is.
    fn period(&self, start: Date, period: u32) -> Option<Vec<Date>> {
        let later = i64::from(period) * i64::from(self.every);
        let mut days: Vec<Date> = match self.often {
            Often::Daily => {
                let day = days_later(start, later)?;
                let is_weekday =
                    self.on.is_empty() || self.on.iter().any(|on| on.day == day.weekday());
                let is_day = self.days.is_empty()
                    || self
                        .days_of_month(start, day.year(), day.month())
                        .contains(&day);
                let is_one = is_weekday && is_day;
                is_one.then_some(day).into_iter().collect()
            }
            Often::Weekly => {
                let week = days_later(self.week_of(start), later.checked_mul(7)?)?;
                let own = [On {
                    nth: None,
                    day: start.weekday(),
                }];
                let on = match self.on.is_empty() {
                    true => own.as_slice(),
                    false => self.on.as_slice(),
                };
                let into_week = |on: &On| i64::from(on.day.since(self.week_starts));
                on.iter()
                    .filter_map(|on| days_later(week, into_week(on)))
                    .collect()
            }
            Often::Monthly => {
                let months = i64::from(start.year()) * 12 + i64::from(start.month()) - 1 + later;
                let year = i16::try_from(months.div_euclid(12)).ok()?;
                let month = i8::try_from(months.rem_euclid(12)).ok()? + 1;
                Date::new(year, month, 1).ok()?;
                self.days_of_month(start, year, month)
            }
            Often::Yearly => {
                let year = i16::try_from(i64::from(start.year()) + later).ok()?;
                Date::new(year, 1, 1).ok()?;
                let is_on_its_date = self.days.is_empty() && self.on.is_empty();
                let months = match (self.months.is_empty(), is_on_its_date) {
                    (false, _) => self.months.clone(),
                    (true, true) => vec![start.month()],
                    (true, false) => (1..=12).collect(),
                };
                let months = months.into_iter();
                months
                    .flat_map(|month| self.days_of_month(start, year, month))
                    .collect()
            }
        };
        days.retain(|day| self.takes_month(*day));
        days.sort();
        days.dedup();
        let mut days = picked(days, &self.picks);
        days.retain(|day| *day >= start);
        Some(days)
    }

    fn week_of(&self, day: Date) -> Date {
        let into = i64::from(day.weekday().since(self.week_starts));
        days_later(day, -into).unwrap_or(day)
    }

    /// How many days each day or week of the rule comes to, where all have as many.
    fn even(&self) -> Option<u32> {
        let is_filtered = !self.months.is_empty() || !self.picks.is_empty();
        match self.often {
            Often::Daily if !is_filtered && self.on.is_empty() && self.days.is_empty() => Some(1),
            Often::Weekly if !is_filtered => u32::try_from(self.on.len().max(1)).ok(),
            _ => None,
        }
    }

    /// Which day or week of the rule, counted from the start's, `day` is in or after.
    fn even_period_of(&self, start: Date, day: Date) -> u32 {
        let long = match self.often {
            Often::Weekly => 7,
            _ => 1,
        };
        let from = match self.often {
            Often::Weekly => self.week_of(start),
            _ => start,
        };
        let passed = days_between(from, day).max(0) / (long * i64::from(self.every));
        u32::try_from(passed).unwrap_or(u32::MAX)
    }
}

impl<'a> Dates<'a> {
    fn beginning(rule: &'a Rule, start: Date) -> Dates<'a> {
        Dates {
            rule,
            start,
            period: 0,
            held: Vec::new().into_iter(),
            n: 0,
        }
    }

    /// Goes on from a day or a week of a rule that has as many days in each.
    fn at_period(rule: &'a Rule, start: Date, each: u32, period: u32) -> Dates<'a> {
        let mut dates = Dates::beginning(rule, start);
        if let Some(whole) = period.checked_sub(1) {
            let first = rule.period(start, 0).unwrap_or_default().len();
            let first = u32::try_from(first).unwrap_or(0);
            dates.n = first.saturating_add(whole.saturating_mul(each));
            dates.period = period;
        }
        dates
    }

    /// The days from `day` on.
    pub(crate) fn from(
        rule: &'a Rule,
        start: Date,
        day: Date,
    ) -> impl Iterator<Item = (u32, Date)> {
        let dates = match rule.even() {
            Some(each) => Dates::at_period(rule, start, each, rule.even_period_of(start, day)),
            None => Dates::beginning(rule, start),
        };
        dates.skip_while(move |(_, date)| *date < day)
    }

    pub(crate) fn nth(rule: &'a Rule, start: Date, n: u32) -> Option<Date> {
        let mut dates = match rule.even() {
            // The first may have fewer than the others, so the day is in this one or the next.
            Some(each) => Dates::at_period(rule, start, each, n / each),
            None => Dates::beginning(rule, start),
        };
        dates.find_map(|(at, date)| (at == n).then_some(date))
    }
}

impl Iterator for Dates<'_> {
    type Item = (u32, Date);

    fn next(&mut self) -> Option<(u32, Date)> {
        for _ in 0..EMPTY_ON_END {
            if let Some(date) = self.held.next() {
                let n = self.n;
                self.n = n.checked_add(1)?;
                return Some((n, date));
            }
            self.held = self.rule.period(self.start, self.period)?.into_iter();
            self.period = self.period.checked_add(1)?;
        }
        None
    }
}
