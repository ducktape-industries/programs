//! One thing and every time it takes place.
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};

use crate::dates::Dates;
use crate::{Clock, Rule, Unread, Zone};

/// One time: from when to when, on its zone's clock and as moments (Unix ms). What takes whole days ends
/// with the last of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub starts: Clock,
    pub ends: Clock,
    pub from: i64,
    pub to: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    zone: Zone,
    starts: Clock,
    ends: Clock,
    rule: Option<Rule>,
}

fn later(day: Date, days: i64) -> Option<Date> {
    day.checked_add(days.days()).ok()
}

fn between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |span| i64::from(span.get_days()))
}

impl Series {
    /// `ends` may be empty: a day then ends with itself, and what starts at a clock takes no time. `repeats`
    /// is empty for what takes place once.
    pub fn read(starts: &str, ends: &str, zone: &str, repeats: &str) -> Result<Series, Unread> {
        let from = Clock::read(starts)?;
        let to = match ends {
            "" => from,
            ends => Clock::read(ends)?,
        };
        let goes_on = match (from, to) {
            (Clock::Day(from), Clock::Day(to)) => from <= to,
            (Clock::At(from), Clock::At(to)) => from <= to,
            (Clock::Day(_), Clock::At(_)) | (Clock::At(_), Clock::Day(_)) => false,
        };
        if !goes_on {
            return Err(Unread::Ends {
                starts: starts.to_owned(),
                ends: ends.to_owned(),
            });
        }
        let series = Series {
            zone: Zone::named(zone)?,
            starts: from,
            ends: to,
            rule: (!repeats.is_empty())
                .then(|| Rule::read(repeats))
                .transpose()?,
        };
        match series.nth(0) {
            Some(_) => Ok(series),
            None => Err(Unread::Never(repeats.to_owned())),
        }
    }

    pub fn zone(&self) -> &Zone {
        &self.zone
    }

    pub fn rule(&self) -> Option<&Rule> {
        self.rule.as_ref()
    }

    /// How many days after its first one time ends.
    fn days_long(&self) -> i64 {
        between(self.starts.day(), self.ends.day())
    }

    fn on(&self, day: Date) -> Option<Span> {
        let last = later(day, self.days_long())?;
        let moved = |clock: Clock, day: Date| match clock {
            Clock::Day(_) => Clock::Day(day),
            Clock::At(at) => Clock::At(DateTime::from_parts(day, at.time())),
        };
        let (starts, ends) = (moved(self.starts, day), moved(self.ends, last));
        let over = match ends {
            Clock::Day(last) => later(last, 1)?.at(0, 0, 0, 0),
            Clock::At(at) => at,
        };
        let from = self.zone.moment(starts.from());
        Some(Span {
            starts,
            ends,
            from,
            // where a clock is put back or forward in between, no less than nothing
            to: self.zone.moment(over).max(from),
        })
    }

    fn is_within(&self, rule: &Rule, n: u32, time: &Span) -> bool {
        let by_number = rule.times.is_none_or(|times| n < times);
        let by_date = rule.until.is_none_or(|until| match until.at {
            Clock::Day(last) => time.starts.day() <= last,
            Clock::At(last) if until.in_utc => time.from <= Zone::utc().moment(last),
            Clock::At(last) => time.starts.from() <= last,
        });
        by_number && by_date
    }

    /// The nth time, the first being 0.
    pub fn nth(&self, n: u32) -> Option<Span> {
        let Some(rule) = &self.rule else {
            return (n == 0).then(|| self.on(self.starts.day())).flatten();
        };
        let time = self.on(Dates::nth(rule, self.starts.day(), n)?)?;
        self.is_within(rule, n, &time).then_some(time)
    }

    /// The times that are not over at a moment (Unix ms), in order, each with how many came before it.
    pub fn since(&self, at: i64) -> impl Iterator<Item = (u32, Span)> {
        // a day early, since what takes whole days may be asked for by another zone's day
        let day = self.zone.clock(at).date();
        let day = later(day, -self.days_long() - 1).unwrap_or(day);
        let once = self.rule.is_none().then_some((0, self.starts.day()));
        let rule = self.rule.as_ref();
        let again = rule.map(|rule| Dates::from(rule, self.starts.day(), day));
        let days = once.into_iter().chain(again.into_iter().flatten());
        let times = days.map_while(|(n, day)| Some((n, self.on(day)?)));
        let there = times
            .take_while(move |(n, time)| rule.is_none_or(|rule| self.is_within(rule, *n, time)));
        there.skip_while(move |(_, time)| time.to < at)
    }

    /// The moment (Unix ms) by which every time is over. None for what goes on.
    pub fn over_by(&self) -> Option<i64> {
        let Some(rule) = &self.rule else {
            return self.nth(0).map(|time| time.to);
        };
        let of_the_last = |day: Date| self.on(day).map(|time| time.to);
        match (rule.times, rule.until) {
            (Some(times), _) => self.nth(times.checked_sub(1)?).map(|time| time.to),
            // a moment of UTC may be the next day already where the thing is
            (None, Some(until)) => of_the_last(later(until.at.day(), 1)?),
            (None, None) => None,
        }
    }

    /// The last of its times, with how many came before it. None for what goes on.
    pub fn last(&self) -> Option<(u32, Span)> {
        let by = self.over_by()?;
        let every = self.rule.as_ref().map_or(1, |rule| i64::from(rule.every));
        let a_while = every.saturating_mul(400 * 24 * 60 * 60_000);
        let among = |at: i64| self.since(at).last();
        among(by.saturating_sub(a_while)).or_else(|| among(i64::MIN))
    }

    /// Whether `other` takes place as often as this does from its nth time on, so that each of its times is
    /// one of these, moved: where both have as many in every period and begin as far into theirs.
    pub fn keeps_pace_with(&self, n: u32, other: &Series) -> bool {
        let (rule, others) = match (&self.rule, &other.rule) {
            (None, None) => return true,
            (Some(rule), Some(others)) => (rule, others),
            (None, Some(_)) | (Some(_), None) => return false,
        };
        let Some(day) = self.nth(n).map(|time| time.starts.day()) else {
            return false;
        };
        if (day == other.starts.day()) & rule.is_the_pattern_of(others) {
            return true;
        }
        let as_often = (rule.often == others.often) & (rule.every == others.every);
        let times = rule.times_a_period(self.starts.day());
        let (Some(times), true) = (
            times.filter(|_| times == others.times_a_period(other.starts.day())),
            as_often,
        ) else {
            return false;
        };
        let period = |of: &Series, by: &Rule, n: u32| Some(by.period_of(of.nth(n)?.starts.day()));
        let first = (period(self, rule, n), period(other, others, 0));
        (1..=times as u32).all(|after| {
            let here = period(self, rule, n + after).zip(first.0);
            let there = period(other, others, after).zip(first.1);
            match (here, there) {
                (Some((here, first)), Some((there, others_first))) => {
                    here - first == there - others_first
                }
                // one of them ends before
                _ => true,
            }
        })
    }
}
