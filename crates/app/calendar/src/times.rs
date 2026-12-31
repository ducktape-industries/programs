//! An event with the patterns it takes place by, and each time of it: where it stands, and whether it is
//! still on.
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{Error, QueryCtx, invalid};
use recurring::{Clock, Date, Series, Span, Unread, Zone, days_from, goes_on_from};

use crate::state::{Day, EVENTS, EventRow, Gap, How, MOVED, NEVER, Place, TimeRow, of_time};
use crate::{EventId, Goes, Moved, OUTSIDE, Stands, Stretch, Time, When};

/// As many times in a row as are passed over because each was called off or moved.
const PASSED_OVER: usize = 400;

const DAY: i64 = 24 * 60 * 60_000;

pub(crate) fn unread(why: Unread) -> Error {
    invalid(why.to_string())
}

pub(crate) fn day(date: Date) -> Day {
    let year = u32::from(date.year().max(0).unsigned_abs());
    let (month, day) = (date.month().unsigned_abs(), date.day().unsigned_abs());
    year * 10_000 + u32::from(month) * 100 + u32::from(day)
}

/// The moment (Unix ms) as programs have it.
pub(crate) fn moment(at: i64) -> u64 {
    u64::try_from(at).unwrap_or(0)
}

/// The same moment as `recurring` has it.
pub(crate) fn of_moment(at: u64) -> i64 {
    i64::try_from(at).unwrap_or(i64::MAX)
}

fn series(when: &When) -> Result<Series, Unread> {
    let zone = when.zone.as_deref().unwrap_or("UTC");
    let ends = when.ends.as_deref().unwrap_or_default();
    let repeats = when.repeats.as_deref().unwrap_or_default();
    Series::read(&when.starts, ends, zone, repeats)
}

/// A stretch of an event as it reads.
#[derive(Clone, Debug)]
pub(crate) struct Pattern {
    pub rule: u32,
    pub first: u32,
    pub until: Option<u32>,
    pub series: Series,
    pub when: When,
}

impl Pattern {
    pub(crate) fn read(stretch: &Stretch) -> Result<Pattern, Unread> {
        Ok(Pattern {
            rule: stretch.rule,
            first: stretch.first,
            until: stretch.until,
            series: series(&stretch.when)?,
            when: stretch.when.clone(),
        })
    }

    fn holds(&self, n: u32) -> bool {
        n >= self.first && self.until.is_none_or(|until| n < until)
    }

    /// Another took its place before its first time came, and it still says what its names stood for.
    pub(crate) fn holds_none(&self) -> bool {
        self.until.is_some_and(|until| until <= self.first)
    }

    /// Whether each name that `other` gave is one of its own.
    pub(crate) fn has_each_name_of(&self, other: &Pattern) -> bool {
        let last = |of: &Pattern| Some(of.first.saturating_add(of.series.last()?.0));
        let has_as_many = match (last(self), last(other)) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(own), Some(others)) => own >= others,
        };
        self.rule == other.rule && self.first <= other.first && has_as_many
    }

    fn is_whole_days(&self) -> bool {
        let first = self.series.nth(0);
        first.is_some_and(|first| matches!(first.starts, Clock::Day(_)))
    }

    /// Where the rule has its time `n`, though another pattern goes on from there by now.
    fn nth(&self, n: u32) -> Option<Span> {
        self.series.nth(n.checked_sub(self.first)?)
    }

    /// The times that are not over at a moment (Unix ms), in order.
    pub(crate) fn since(&self, at: i64) -> impl Iterator<Item = (Time, Span)> {
        let times = self.series.since(at);
        let named = times.map(|(before, span)| (self.first.saturating_add(before), span));
        let held = named.take_while(|(n, _)| self.until.is_none_or(|until| *n < until));
        held.map(|(n, span)| (Time { rule: self.rule, n }, span))
    }

    /// The names of the times that began by a moment (Unix ms), the newest first, however many there were.
    pub(crate) fn back_from(&self, at: i64) -> impl Iterator<Item = Time> {
        let began = |n: u32| self.nth(n).filter(|span| span.from <= at).is_some();
        let next = self.since(at).find(|(_, span)| span.from > at);
        let last = match next {
            Some((time, _)) => time.n.checked_sub(1),
            None => self.last().map(|(time, _)| time.n),
        };
        let last = last.filter(|last| *last >= self.first && began(*last));
        let numbers = last.map(|last| (self.first..=last).rev());
        let named = numbers.into_iter().flatten();
        named.map(|n| Time { rule: self.rule, n })
    }

    fn last(&self) -> Option<(Time, Span)> {
        let n = match self.until {
            Some(until) => until.checked_sub(1)?,
            None => self.first.saturating_add(self.series.last()?.0),
        };
        Some((Time { rule: self.rule, n }, self.nth(n)?))
    }
}

/// One time of an event: where it stands, and what was changed of it.
#[derive(Clone, Debug)]
pub(crate) struct Occasion {
    pub time: Time,
    pub span: Span,
    pub zone: Option<String>,
    pub row: Option<TimeRow>,
    pub stands: Stands,
}

impl Occasion {
    /// The same time where somebody proposes to move it, for as long as it takes now. What has a clock goes to
    /// a clock, and whole days to a day.
    pub(crate) fn gone_to(&self, goes: &Goes) -> Option<Occasion> {
        let zone = goes.zone.as_deref().map(Zone::named);
        let zone = zone.transpose().ok()?;
        let was = self.span;
        let span = match (Clock::read(&goes.starts).ok()?, was.starts, was.ends, zone) {
            (Clock::At(starts), Clock::At(_), Clock::At(_), Some(zone)) => {
                let from = zone.moment(starts);
                let to = from + was.to - was.from;
                Span {
                    starts: Clock::At(starts),
                    ends: Clock::At(zone.clock(to)),
                    from,
                    to,
                }
            }
            (Clock::Day(starts), Clock::Day(first), Clock::Day(last), None) => {
                let days = i64::from(first.until(starts).ok()?.get_days());
                Span {
                    starts: Clock::Day(starts),
                    ends: Clock::Day(days_from(last, days)),
                    from: was.from + days * DAY,
                    to: was.to + days * DAY,
                }
            }
            _ => return None,
        };
        Some(Occasion {
            span,
            zone: goes.zone.clone(),
            ..self.clone()
        })
    }

    pub(crate) fn is_whole_days(&self) -> bool {
        matches!(self.span.starts, Clock::Day(_))
    }

    /// It takes no time of its own, as an agent's work.
    pub(crate) fn has_no_end(&self) -> bool {
        self.span.from == self.span.to
    }

    /// The zone its clock is of. Whole days are read by whoever's day is meant.
    pub(crate) fn zone(&self, or: &Zone) -> Zone {
        let own = self.zone.as_deref().map(Zone::named);
        own.and_then(Result::ok).unwrap_or_else(|| or.clone())
    }

    /// From when to when it is (Unix ms): of whole days, as `reader`'s days are.
    pub(crate) fn moments(&self, reader: &Zone) -> (i64, i64) {
        match (self.span.starts, self.span.ends) {
            (Clock::Day(first), Clock::Day(last)) => {
                let over = last.tomorrow().unwrap_or(last);
                let at = |day: Date| reader.moment(day.at(0, 0, 0, 0));
                (at(first), at(over))
            }
            _ => (self.span.from, self.span.to),
        }
    }

    /// The dates it touches on its own clock.
    pub(crate) fn dates(&self) -> (Date, Date) {
        let first = self.span.starts.day();
        let last = match self.span.ends {
            Clock::Day(last) => last,
            Clock::At(at) => {
                let is_midnight = (at.hour(), at.minute()) == (0, 0);
                let ends_with_the_day = is_midnight && at.date() > first;
                match ends_with_the_day {
                    true => at.date().yesterday().unwrap_or(first),
                    false => at.date(),
                }
            }
        };
        (first, last.max(first))
    }

    pub(crate) fn is_moved(&self) -> bool {
        let is_elsewhere = self.row.as_ref().is_some_and(|row| row.at.is_some());
        is_elsewhere && self.time.rule != OUTSIDE
    }

    pub(crate) fn is_on(&self) -> bool {
        self.stands == Stands::On
    }

    /// Bringing a time back puts it on again even where its date never changed.
    pub(crate) fn put(&self, event: &EventRow) -> u64 {
        let put = self
            .row
            .as_ref()
            .filter(|row| row.at.is_some() || row.how == How::OnAgain);
        put.map_or(event.stretched, |row| row.changed.at)
    }
}

pub(crate) fn placed(place: &Place) -> Result<Span, Unread> {
    let when = When {
        starts: place.starts.clone(),
        ends: place.ends.clone(),
        zone: place.zone.clone(),
        repeats: None,
    };
    let once = series(&when)?;
    once.nth(0).ok_or(Unread::Never(String::new()))
}

/// The same time on another zone's clock. Whole days are the same dates everywhere.
pub(crate) fn on_clock_of(place: Place, zone: Option<&str>) -> Result<Place, Error> {
    let span = placed(&place).map_err(unread)?;
    let Some(zone) = zone.filter(|zone| place.zone.as_deref() != Some(*zone)) else {
        return Ok(place);
    };
    let zone = Zone::named(zone).map_err(unread)?;
    let shown = |clock: Clock, at: i64| match clock {
        Clock::Day(day) => day.to_string(),
        Clock::At(_) => Clock::At(zone.clock(at)).to_string(),
    };
    Ok(Place {
        starts: shown(span.starts, span.from),
        ends: place.ends.map(|_| shown(span.ends, span.to)),
        zone: Some(zone.name().to_owned()),
    })
}

/// Where a time is to go, on the clock of the zone its event keeps.
pub(crate) fn goes_to(to: Moved, own: Option<&str>) -> Result<Place, Error> {
    let place = Place {
        starts: to.starts.trim().to_owned(),
        ends: to.ends.map(|ends| ends.trim().to_owned()),
        zone: to.zone.or_else(|| own.map(str::to_owned)),
    };
    if place.zone.is_none() && place.starts.contains(' ') {
        return Err(invalid(format!(
            "event {} has whole days and no zone: say in zone whose clock this is",
            to.event
        )));
    }
    on_clock_of(place, own)
}

/// An event and the patterns it takes place by, the last being the one in force.
#[derive(Clone, Debug)]
pub(crate) struct Timed {
    pub id: EventId,
    pub row: EventRow,
    pub patterns: Vec<Pattern>,
}

impl Timed {
    pub(crate) fn of(id: EventId, row: EventRow) -> Result<Timed, Error> {
        let stretches = row.stretches.iter().filter_map(|stretch| stretch.read());
        let patterns = stretches.map(|stretch| Pattern::read(&stretch));
        Ok(Timed {
            id,
            patterns: patterns.collect::<Result<_, _>>().map_err(unread)?,
            row,
        })
    }

    pub(crate) fn find(ctx: &QueryCtx, id: EventId) -> Result<Option<Timed>, Error> {
        let row = EVENTS.get(ctx, &id)?;
        row.map(|row| Timed::of(id, row)).transpose()
    }

    pub(crate) fn get(ctx: &QueryCtx, id: EventId) -> Result<Timed, Error> {
        Timed::of(id, crate::state::event(ctx, id)?)
    }

    /// The pattern in force.
    pub(crate) fn pattern(&self) -> Result<&Pattern, Error> {
        let last = self.patterns.last();
        last.ok_or_else(|| invalid(format!("event {} has no time", self.id)))
    }

    /// The patterns that have times of it, in order.
    fn with_times(&self) -> impl DoubleEndedIterator<Item = &Pattern> {
        self.patterns.iter().filter(|pattern| !pattern.holds_none())
    }

    /// Whether it takes place once, whatever was done beside that by hand.
    pub(crate) fn is_single(&self) -> bool {
        self.with_times().count() == 1 && !self.repeats()
    }

    /// Whether it goes on without an end.
    pub(crate) fn is_endless(&self) -> bool {
        let last = self.patterns.last();
        self.row.off.is_none() && last.is_some_and(|last| last.series.over_by().is_none())
    }

    /// Whether no time of it to come is on a clock.
    pub(crate) fn is_of_whole_days(&self) -> bool {
        self.row.elsewhere.is_empty() && self.patterns.iter().all(Pattern::is_whole_days)
    }

    /// Whether one of its times began within a gap, whatever became of it.
    pub(crate) fn has_one_in(&self, ctx: &QueryCtx, gap: Gap) -> Result<bool, Error> {
        let (from, to) = (of_moment(gap.from), of_moment(gap.to));
        let is_in = |span: &Span| (from..to).contains(&span.from);
        let by_rule = self.patterns.iter().any(|pattern| {
            let mut times = pattern.since(from).take_while(|(_, span)| span.from < to);
            times.any(|(_, span)| is_in(&span))
        });
        Ok(by_rule || self.by_themselves(ctx)?.iter().any(|one| is_in(&one.span)))
    }

    pub(crate) fn repeats(&self) -> bool {
        let last = self.patterns.last();
        last.is_some_and(|pattern| pattern.series.rule().is_some())
    }

    /// The only time of one that takes place once.
    pub(crate) fn only_time(&self) -> Result<Time, Error> {
        let pattern = self.pattern()?;
        Ok(Time {
            rule: pattern.rule,
            n: pattern.first,
        })
    }

    fn stands(&self, span: &Span, row: Option<&TimeRow>, is_in_force: bool) -> Stands {
        let from = moment(span.from);
        let is_after_the_end = self.row.off.is_some_and(|off| from >= off.at);
        let is_in_a_gap = { self.row.gaps.iter() }.any(|gap| (gap.from..gap.to).contains(&from));
        match row.and_then(|row| row.off) {
            _ if !is_in_force || is_after_the_end || is_in_a_gap => Stands::NoLonger,
            Some(_) => Stands::CalledOff,
            None => Stands::On,
        }
    }

    /// One time of it, or none where it never had such.
    pub(crate) fn occasion(&self, ctx: &QueryCtx, time: Time) -> Result<Option<Occasion>, Error> {
        let row = MOVED.get(ctx, &of_time(self.id, time))?;
        Ok(self.occasion_of(time, row))
    }

    fn occasion_of(&self, time: Time, row: Option<TimeRow>) -> Option<Occasion> {
        let place = row.as_ref().and_then(|row| row.at.clone());
        let of_the_rule = self.patterns.iter().filter(|one| one.rule == time.rule);
        let mut having = of_the_rule.filter_map(|one| Some((one, one.nth(time.n)?)));
        let in_force = having.clone().find(|(one, _)| one.holds(time.n));
        let is_in_force = in_force.is_some() || time.rule == OUTSIDE;
        let (span, zone) = match place {
            Some(place) => (placed(&place).ok()?, place.zone),
            None => {
                // what a rule had before it was changed still answers, by the day it was for
                let (pattern, span) = in_force.or_else(|| having.next_back())?;
                (span, pattern.when.zone.clone())
            }
        };
        Some(Occasion {
            time,
            span,
            zone,
            stands: self.stands(&span, row.as_ref(), is_in_force),
            row,
        })
    }

    /// When one time takes place by its rule, and the rule as it goes on from there: what `set_when` takes
    /// to leave all of that as it is. None for a time in no rule that is in force.
    pub(crate) fn goes_on(&self, time: Time) -> Option<When> {
        let mut patterns = self.patterns.iter();
        let pattern = patterns.find(|one| one.rule == time.rule && one.holds(time.n))?;
        let span = pattern.nth(time.n)?;
        let When {
            ends,
            zone,
            repeats,
            ..
        } = pattern.when.clone();
        let rule = |rule: String| goes_on_from(&rule, time.n - pattern.first);
        Some(When {
            starts: span.starts.to_string(),
            ends: ends.map(|_| span.ends.to_string()),
            zone,
            repeats: repeats.map(rule),
        })
    }

    /// Since when a time takes place no more (Unix ms).
    pub(crate) fn gone_since(&self, one: &Occasion) -> u64 {
        let from = moment(one.span.from);
        let by_itself = one.row.as_ref().and_then(|row| row.off);
        let with_all = self.row.off.filter(|off| from >= off.at);
        let gap = { self.row.gaps.iter() }.find(|gap| (gap.from..gap.to).contains(&from));
        let since = by_itself.or(with_all).map(|off| off.at);
        let since = since.or(gap.map(|gap| gap.from));
        since.unwrap_or(self.row.stretched)
    }

    pub(crate) fn time(&self, ctx: &QueryCtx, time: Time) -> Result<Occasion, Error> {
        self.occasion(ctx, time)?.ok_or_else(|| {
            invalid(format!(
                "event {} has no time {}-{}: times lists those it has, each by its rule and n",
                self.id, time.rule, time.n
            ))
        })
    }

    /// Those its patterns have where they have them, that are not over at a moment (Unix ms), called off
    /// ones among them, each pattern's in order.
    pub(crate) fn by_rule<'a>(
        &'a self,
        ctx: &'a QueryCtx,
        at: i64,
        before: i64,
    ) -> impl Iterator<Item = Result<Occasion, Error>> + 'a {
        let patterns = self.patterns.iter();
        let times = patterns.flat_map(move |pattern| {
            let since = pattern.since(at);
            since.take_while(move |(_, span)| span.from < before)
        });
        times.filter_map(move |(time, _)| {
            let occasion = match self.occasion(ctx, time) {
                Ok(occasion) => occasion?,
                Err(why) => return Some(Err(why)),
            };
            (!occasion.is_moved()).then_some(Ok(occasion))
        })
    }

    /// The times that stand elsewhere than their rule has them and are still to come.
    pub(crate) fn elsewhere(&self, ctx: &QueryCtx) -> Result<Vec<Occasion>, Error> {
        let times = self.row.elsewhere.iter();
        let occasions = times.map(|time| self.occasion(ctx, *time));
        let occasions = occasions.collect::<Result<Vec<_>, _>>()?;
        Ok(occasions.into_iter().flatten().collect())
    }

    /// Every time that stands elsewhere than its rule has it, or in no rule, the past ones too.
    pub(crate) fn by_themselves(&self, ctx: &QueryCtx) -> Result<Vec<Occasion>, Error> {
        let rows = MOVED.scan(ctx, MOVED.prefix_of(&self.id))?.into_iter();
        let ones = rows.filter(|(_, row)| row.at.is_some());
        let ones =
            ones.filter_map(|((_, rule, n), row)| self.occasion_of(Time { rule, n }, Some(row)));
        Ok(ones.collect())
    }

    /// Of the times that are not over at a moment (Unix ms), the one that `when` answers the soonest moment
    /// for. It answers none for those that aren't meant, and never sooner for a later time of one rule.
    pub(crate) fn soonest(
        &self,
        ctx: &QueryCtx,
        at: i64,
        when: impl Fn(&Occasion) -> Option<i64>,
    ) -> Result<Option<(i64, Occasion)>, Error> {
        let mut found: Vec<(i64, Occasion)> = Vec::new();
        for pattern in &self.patterns {
            for (time, _) in pattern.since(at).take(PASSED_OVER) {
                let Some(one) = self.occasion(ctx, time)?.filter(|one| !one.is_moved()) else {
                    continue;
                };
                if let Some(moment) = when(&one) {
                    found.push((moment, one));
                    break;
                }
            }
        }
        for one in self.elsewhere(ctx)? {
            if let Some(moment) = when(&one).filter(|_| one.span.to >= at) {
                found.push((moment, one));
            }
        }
        Ok(found.into_iter().min_by_key(|(moment, _)| *moment))
    }

    /// The time that is on or comes next, else the last there was. Of an event that was called off, the last
    /// before that, or the first there would have been.
    pub(crate) fn nearest(&self, ctx: &QueryCtx) -> Result<Option<Occasion>, Error> {
        let now = of_moment(ctx.env().time);
        let next = self.soonest(ctx, now, |one| one.is_on().then_some(one.span.from))?;
        match next {
            Some((_, next)) => Ok(Some(next)),
            None => self.last_there_was(ctx),
        }
    }

    /// The newest that took place, or else the newest of those that were called off.
    fn last_there_was(&self, ctx: &QueryCtx) -> Result<Option<Occasion>, Error> {
        let by = of_moment(self.row.off.map_or(ctx.env().time, |off| off.at));
        let mut found = self.by_themselves(ctx)?;
        for pattern in self.with_times() {
            for time in pattern.back_from(by).take(PASSED_OVER) {
                let one = self.occasion(ctx, time)?;
                let Some(one) = one.filter(|one| !one.is_moved()) else {
                    continue;
                };
                let took_place = one.is_on();
                found.push(one);
                if took_place {
                    break;
                }
            }
        }
        if found.is_empty() {
            let first = |pattern: &Pattern| Time {
                rule: pattern.rule,
                n: pattern.first,
            };
            let to_come = match self.row.off {
                Some(_) => self.with_times().next().map(first),
                None => self
                    .with_times()
                    .rev()
                    .find_map(Pattern::last)
                    .map(|last| last.0),
            };
            let to_come = to_come.map(|time| self.occasion(ctx, time)).transpose()?;
            found.extend(to_come.flatten());
        }
        let newest = found
            .into_iter()
            .max_by_key(|one| (one.is_on(), one.span.from));
        Ok(newest)
    }

    /// The first date and the last of all its patterns come to.
    pub(crate) fn dates(&self) -> (Day, Day) {
        let first = self.with_times().next();
        let first = first.and_then(|pattern| pattern.series.nth(0));
        let first = first.map_or(0, |span| day(span.starts.day()));
        let Some(pattern) = self.patterns.last() else {
            return (first, first);
        };
        let zone = pattern.series.zone();
        let on = |at: i64| day(zone.clock(at).date());
        let last = pattern.series.over_by().map_or(NEVER, on);
        let last = match self.row.off {
            Some(off) => last.min(on(of_moment(off.at))),
            None => last,
        };
        (first, last.max(first))
    }
}

/// Events by their number, each read once.
#[derive(Default)]
pub(crate) struct Read {
    events: BTreeMap<EventId, Option<Rc<Timed>>>,
}

impl Read {
    pub(crate) fn event(
        &mut self,
        ctx: &QueryCtx,
        id: EventId,
    ) -> Result<Option<Rc<Timed>>, Error> {
        if let Some(event) = self.events.get(&id) {
            return Ok(event.clone());
        }
        let event = Timed::find(ctx, id)?.map(Rc::new);
        self.events.insert(id, event.clone());
        Ok(event)
    }
}
