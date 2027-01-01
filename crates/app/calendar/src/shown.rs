//! One time of an event as it is answered: when it is on a reader's clock, who is in it with what each said,
//! what came of an agent's work, how far what is due is, and whether it begins before what it comes after.
//! What a time of whole days is about is read by the reader's own day.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::{Later, Open};
use agents_trait::{PageRequest, Which, Work};
use program::within::ask_where_known;
use recurring::{Clock, Zone};
use store::standings::{On, Stage, Standing, Tone};

use crate::state::{ANSWERS, CAME, CameRow, DONE, SEATS, SeatRow, ZONES, of_time, seats};
use crate::times::{Occasion, Read, Timed, moment, of_moment};
use crate::{
    Came, Due, Event, EventId, Far, Seat, Shown, Step, There, Whole, due, links, rules, talked,
    telling,
};

/// As many of its people as a time names.
const PEOPLE: usize = 6;
/// As many as the event itself names.
pub(crate) const SEATED: usize = 50;

const DONE_WORD: &str = "Done";
const OPEN_WORD: &str = "Not done";

/// What was read for one answer: each event once, and how the things that have to be done stand.
#[derive(Default)]
pub(crate) struct Seen {
    pub events: Read,
    standings: BTreeMap<String, Standing>,
    asked: BTreeSet<String>,
}

impl Seen {
    fn thing(event: &Timed) -> Option<String> {
        let with = event.row.with.as_deref().and_then(links::address);
        with.filter(|_| event.row.is_due && event.is_single())
    }

    /// Asks how the things of these events stand, all of one program at once.
    pub(crate) fn look(&mut self, ctx: &QueryCtx, events: &[Rc<Timed>]) -> Result<(), Error> {
        let mut things = BTreeSet::new();
        for event in events {
            things.extend(Seen::thing(event));
            for before in &event.row.after {
                let before = self.events.event(ctx, *before)?;
                things.extend(before.and_then(|before| Seen::thing(&before)));
            }
        }
        things.retain(|thing| !self.asked.contains(thing));
        self.standings.extend(links::standings(ctx, &things));
        self.asked.extend(things);
        Ok(())
    }

    fn standing(&mut self, ctx: &QueryCtx, event: &Timed) -> Option<Standing> {
        let thing = Seen::thing(event)?;
        if self.asked.insert(thing.clone()) {
            self.standings.extend(links::standings(ctx, [&thing]));
        }
        self.standings.get(&thing).cloned()
    }

    /// How far what has to be done by a time is. Over with its thing says how that ended, in its own word.
    pub(crate) fn due(
        &mut self,
        ctx: &QueryCtx,
        event: &Timed,
        one: &Occasion,
    ) -> Result<Option<Due>, Error> {
        if !event.row.is_due {
            return Ok(None);
        }
        let marked = DONE.get(ctx, &of_time(event.id, one.time))?;
        let standing = self.standing(ctx, event);
        let by_the_thing = standing.is_some();
        let by_hand = match marked {
            Some(_) => Stage::Over {
                word: DONE_WORD.to_owned(),
                tone: Tone::Good,
            },
            None => Stage::Unstarted {
                word: OPEN_WORD.to_owned(),
            },
        };
        let stands = standing.map_or(by_hand, |standing| standing.stage);
        Ok(Some(Due {
            with: event.row.with.clone(),
            stands: Open::from(stands),
            by_the_thing,
            marked,
        }))
    }

    /// Whether a time holds back nothing that comes after it: it is past, called off or done.
    pub(crate) fn is_over(
        &mut self,
        ctx: &QueryCtx,
        event: &Timed,
        one: &Occasion,
    ) -> Result<bool, Error> {
        let is_past = one.span.to < of_moment(ctx.env().time);
        if is_past || !one.is_on() {
            return Ok(true);
        }
        let due = self.due(ctx, event, one)?;
        let stage = due.and_then(|due| due.stands.read());
        Ok(stage.is_some_and(|stage| stage.is_over()))
    }

    /// The only time of an event that comes before another or after it.
    pub(crate) fn only(
        &mut self,
        ctx: &QueryCtx,
        id: EventId,
    ) -> Result<Option<(Rc<Timed>, Occasion)>, Error> {
        let Some(event) = self.events.event(ctx, id)? else {
            return Ok(None);
        };
        let one = event.occasion(ctx, event.only_time()?)?;
        Ok(one.map(|one| (event, one)))
    }
}

/// When one is, on the clock its reader goes by.
struct Read_ {
    starts: String,
    ends: String,
    from: u64,
    to: u64,
}

fn read(one: &Occasion, zone: &Zone) -> Read_ {
    let (from, to) = one.moments(zone);
    let at = |clock: Clock, moment: i64| match clock {
        Clock::Day(_) => clock.to_string(),
        Clock::At(_) => Clock::At(zone.clock(moment)).to_string(),
    };
    Read_ {
        starts: at(one.span.starts, from),
        ends: at(one.span.ends, to),
        from: moment(from),
        to: moment(to),
    }
}

const STOOD_STILL: &str = "the workspace stood still as this time came";
const WENT_ON: &str = "it said nothing before the next time came";
const SAID_NOTHING: &str = "it stopped and said nothing";

/// How far each agent is that is at work at a time, or rests there with something to come.
fn at_work(ctx: &QueryCtx, event: EventId, one: &Occasion) -> BTreeMap<AccountNumber, Work> {
    let Some(link) = telling::link(ctx, event, Some(one.time)) else {
        return BTreeMap::new();
    };
    let asked = agents_trait::Query::At {
        which: Which::Link(link),
        page: PageRequest::first(PEOPLE as u64),
    };
    let said = ask_where_known::<agents_trait::Op>(ctx, &asked)
        .ok()
        .flatten();
    let Some(agents_trait::Reply::At(work)) = said else {
        return BTreeMap::new();
    };
    let work = work.items.into_iter().filter_map(|work| work.read());
    work.map(|work| (work.agent, work)).collect()
}

/// What came of an agent's work at one time. None before it is to be asked.
fn came(
    event: &Timed,
    one: &Occasion,
    seat: &SeatRow,
    row: Option<CameRow>,
    current: impl FnOnce() -> Option<Work>,
) -> Option<Came> {
    let nothing = |asked: u64, why: &str| Came {
        asked,
        far: Far::NotDone,
        said: None,
        seq: None,
        why: Some(why.to_owned()),
        booked_for: Later(None),
    };
    let Some(row) = row else {
        let was_to_come = one.is_on()
            && of_moment(seat.since) <= one.span.from
            && of_moment(one.put(&event.row)) <= one.span.from;
        let is_past = one.span.from < of_moment(event.row.looked);
        return (was_to_come && is_past).then(|| nothing(moment(one.span.from), STOOD_STILL));
    };
    if let Some(why) = &row.ended {
        return Some(nothing(row.asked, why));
    }
    if let Some(line) = row.said {
        return Some(Came {
            asked: row.asked,
            far: Far::Said,
            said: Some(line.text),
            seq: Some(line.seq),
            why: None,
            booked_for: Later(None),
        });
    }
    if talked::is_over(event, one) {
        return Some(nothing(row.asked, WENT_ON));
    }
    let (far, why, booked_for) = match current() {
        Some(Work {
            waits_on: Some(on),
            booked_for,
            ..
        }) => {
            let (why, time) = match on {
                On::Words(words) => (words, booked_for.0),
                On::Account(_) | On::Accounts(_) => ("somebody's answer".to_owned(), None),
                On::Link(link) => (link, None),
            };
            (Far::Waits, Some(why), time)
        }
        Some(work) if work.is_at_work => (Far::Works, None, None),
        Some(work) if work.rests_since.is_some() => {
            (Far::NotDone, Some(SAID_NOTHING.to_owned()), None)
        }
        _ => (Far::Asked, None, None),
    };
    Some(Came {
        asked: row.asked,
        far,
        said: None,
        seq: None,
        why,
        booked_for: Later(booked_for),
    })
}

/// The first of those in an event, those asked for before the others.
fn there(
    ctx: &QueryCtx,
    event: &Timed,
    one: &Occasion,
    of: &[AccountNumber],
    most: usize,
) -> Result<Vec<Open<There>>, Error> {
    let mut seats = seats(ctx, event.id)?;
    seats.sort_by_key(|(account, _)| !of.contains(account));
    let mut there = Vec::new();
    let mut works = None;
    for seat in seats.into_iter().take(most) {
        let (id, rule, n) = of_time(event.id, one.time);
        let key = (id, rule, n, seat.0);
        let said = ANSWERS.get(ctx, &key)?;
        let work = seat.1.work();
        let came = match work {
            Some(_) => came(event, one, &seat.1, CAME.get(ctx, &key)?, || {
                works
                    .get_or_insert_with(|| at_work(ctx, event.id, one))
                    .remove(&seat.0)
            }),
            None => None,
        };
        there.push(Open::from(There {
            account: seat.0,
            answer: said.or(seat.1.answer),
            does: work.map(|work| work.does),
            came: came.map(Open::from),
        }));
    }
    Ok(there)
}

/// Whose clock a time is read by, whom of its people first, and how many of them.
pub(crate) struct Reader<'a> {
    pub zone: &'a Zone,
    pub of: &'a [AccountNumber],
    pub most: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn at_a_glance(zone: &'a Zone, of: &'a [AccountNumber]) -> Reader<'a> {
        Reader {
            zone,
            of,
            most: PEOPLE,
        }
    }
}

pub(crate) fn shown(
    ctx: &QueryCtx,
    seen: &mut Seen,
    event: &Timed,
    one: &Occasion,
    reader: &Reader<'_>,
) -> Result<Shown, Error> {
    let read = read(one, reader.zone);
    let mut over = 0;
    let mut is_early = false;
    for before in &event.row.after {
        let Some((event_, before)) = seen.only(ctx, *before)? else {
            continue;
        };
        match seen.is_over(ctx, &event_, &before)? {
            true => over += 1,
            false => is_early |= begins_before_the_end(one, &before),
        }
    }
    let words = event.row.words();
    let holds = words.as_ref().map_or(0, |words| {
        calendar_contract::in_event(event.row.with.as_deref(), &words.links, &words.place).len()
            as u32
    });
    Ok(Shown {
        event: event.id,
        time: one.time,
        title: event.row.title(),
        is_private: event.row.is_private(),
        sealed: event.row.sealed(),
        starts: read.starts,
        ends: read.ends,
        from: read.from,
        to: read.to,
        is_whole_days: one.is_whole_days(),
        repeats: event.repeats(),
        is_moved: one.is_moved(),
        stands: one.stands,
        is_over: talked::is_over(event, one),
        place: words.map(|words| words.place).unwrap_or_default(),
        people: there(ctx, event, one, reader.of, reader.most)?,
        in_it: event.row.in_it,
        due: seen.due(ctx, event, one)?.map(Open::from),
        after: event.row.after.clone(),
        over,
        is_early: is_early && one.is_on(),
        holds,
    })
}

/// Whether one begins before the end of what it comes after, whole days being those of its own zone.
pub(crate) fn begins_before_the_end(one: &Occasion, before: &Occasion) -> bool {
    let zone = one.zone(&before.zone(&Zone::utc()));
    one.moments(&zone).0 < before.moments(&zone).1
}

pub(crate) fn step(
    ctx: &QueryCtx,
    seen: &mut Seen,
    id: EventId,
    zone: &Zone,
) -> Result<Option<Step>, Error> {
    let Some((event, one)) = seen.only(ctx, id)? else {
        return Ok(None);
    };
    let read = read(&one, zone);
    let people = SEATS.scan(ctx, SEATS.prefix_of(&id).limit(PEOPLE as u64))?;
    Ok(Some(Step {
        event: id,
        time: one.time,
        title: event.row.title(),
        starts: read.starts,
        from: read.from,
        to: read.to,
        is_whole_days: one.is_whole_days(),
        due: seen.due(ctx, &event, &one)?.map(Open::from),
        is_over: seen.is_over(ctx, &event, &one)?,
        people: people
            .into_iter()
            .map(|((_, account), _)| account)
            .collect(),
    }))
}

pub(crate) fn seat(
    ctx: &QueryCtx,
    account: AccountNumber,
    seat: SeatRow,
) -> Result<Open<Seat>, Error> {
    Ok(Open::from(Seat {
        account,
        by: seat.by,
        answer: seat.answer,
        work: seat.work,
        zone: ZONES.get(ctx, &account)?,
    }))
}

pub(crate) fn event(ctx: &QueryCtx, event: &Timed) -> Result<Event, Error> {
    let seated = SEATS.prefix_of(&event.id).limit(SEATED as u64);
    let seated = SEATS.scan(ctx, seated)?.into_iter();
    let people = seated.map(|((_, account), row)| seat(ctx, account, row));
    let row = event.row.clone();
    Ok(Event {
        event: event.id,
        said: row.said,
        revision: row.revision,
        worded: row.worded,
        made: row.made,
        from: row.from,
        stretches: row.stretches,
        off: row.off,
        people: people.collect::<Result<_, _>>()?,
        in_it: row.in_it,
        is_due: row.is_due,
        with: row.with,
        after: row.after,
        later: rules::later(ctx, event.id)?,
    })
}

pub(crate) fn whole(
    ctx: &QueryCtx,
    timed: &Timed,
    one: &Occasion,
    zone: &Zone,
) -> Result<Whole, Error> {
    let mut seen = Seen::default();
    let reader = Reader {
        zone,
        of: &[],
        most: SEATED,
    };
    let event = event(ctx, timed)?;
    let mut steps = |of: &[EventId]| {
        let steps = of.iter().map(|id| step(ctx, &mut seen, *id, zone));
        let steps = steps.collect::<Result<Vec<_>, _>>()?;
        let mut steps: Vec<Step> = steps.into_iter().flatten().collect();
        steps.sort_by_key(|step| (step.from, step.event));
        Ok::<_, Error>(steps.into_iter().map(Open::from).collect())
    };
    let (before, later) = (steps(&event.after)?, steps(&event.later)?);
    Ok(Whole {
        shown: shown(ctx, &mut seen, timed, one, &reader)?,
        event,
        changed: one.row.as_ref().map(|row| row.changed),
        before,
        later,
        goes_on: timed.goes_on(one.time),
    })
}

/// The step of an event is where its moments are; this says whether one time's has come.
pub(crate) fn has_begun(ctx: &QueryCtx, event: &Timed, one: &Occasion) -> Result<bool, Error> {
    let now = of_moment(ctx.env().time);
    let seats = seats(ctx, event.id)?;
    let step = due::step(event, one, &seats).unwrap_or(one.span.from);
    Ok(step <= now)
}
