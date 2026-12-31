//! What calendar answers of its events, and of its links: what one is called, how it stands, what ends a wait
//! there, what a reader may answer from it and which event it leads into.
use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Open;
use recurring::Zone;
use store::PageResponse;
use store::ends::WaitEnd;
use store::found::{FoundBy, FoundLink};
use store::glance::{Glance, GlanceMark};
use store::standings::{On, Stage, Standing, Tone};
use store::things::Thing;

use crate::days::{self, zone};
use crate::shown::{Reader, SEATED, Seen};
use crate::state::{ANSWERS, CALLED, SEATS, ZONES, seats};
use crate::times::{Occasion, Timed, moment, of_moment};
use crate::{
    Address, Answer, EventId, LinkAction, LinkOp, Moved, Op, PageRequest, PageRows, Query, Reply,
    Seat, Shown, Time, Zones, ended, filed, free, joined, listed, said, shown, telling,
};

const OVER: &str = "Over";
const CALLED_OFF: &str = "Called off";
const TO_COME: &str = "To come";
const MOVED_THERE: &str = "Moved there";

/// As many times as one page looks back through where most were called off.
const LOOKED_BACK: u32 = 400;

/// What a path leads to: an event, with the time it names, else the one that is on or comes next, and where
/// that time is to go, if the path proposes it.
struct Led {
    event: Timed,
    one: Occasion,
    is_to_a_time: bool,
    goes: Option<Occasion>,
}

impl Led {
    /// It leads to all of an event that was called off, and this is since when.
    fn is_off_since(&self) -> Option<u64> {
        let off = self.event.row.off.filter(|_| !self.is_to_a_time);
        off.map(|off| off.at)
    }

    /// Whether anything takes place where it leads.
    fn is_on(&self) -> bool {
        self.is_off_since().is_none() && self.one.is_on()
    }

    /// Whether it takes place by now where it was proposed to go.
    fn is_there(&self) -> bool {
        let goes = self.goes.as_ref().filter(|_| self.is_on());
        goes.is_some_and(|goes| goes.span.from == self.one.span.from)
    }

    /// Where it is still to go. What is over goes nowhere, and nobody moves something into the past.
    fn proposed(&self, ctx: &QueryCtx) -> Option<&Occasion> {
        let now = of_moment(ctx.env().time);
        let last = |goes: &Occasion| goes.span.to.min(self.one.span.to);
        let goes = self.goes.as_ref().filter(|goes| last(goes) >= now);
        goes.filter(|_| self.is_on() && !self.is_there())
    }

    /// Whoever asked others to it, and so decides where it goes.
    fn hosts(&self, ctx: &QueryCtx) -> Result<Vec<AccountNumber>, Error> {
        let seats = seats(ctx, self.event.id)?.into_iter();
        let asked = seats.filter(|(who, seat)| seat.by != *who);
        let mut hosts: Vec<AccountNumber> = asked.map(|(_, seat)| seat.by).collect();
        hosts.push(self.event.row.made.by);
        hosts.sort_unstable();
        hosts.dedup();
        Ok(hosts)
    }
}

fn at(ctx: &QueryCtx, path: &[String]) -> Result<Option<Led>, Error> {
    let Some(address) = Address::read(path) else {
        return Ok(None);
    };
    let Some(event) = address.event() else {
        return Ok(None);
    };
    let Some(event) = Timed::find(ctx, event)? else {
        return Ok(None);
    };
    let (time, goes) = match address {
        Address::Time { time, .. } => (Some(time), None),
        Address::To { time, goes, .. } => (Some(time), Some(goes)),
        _ => (None, None),
    };
    let one = match time {
        Some(time) => event.occasion(ctx, time)?,
        None => event.nearest(ctx)?,
    };
    let goes = goes.filter(|_| !event.row.is_private());
    Ok(one.map(|one| Led {
        event,
        goes: goes.and_then(|goes| one.gone_to(&goes)),
        one,
        is_to_a_time: time.is_some(),
    }))
}

fn preview(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    if let Some(Address::Day(day)) = Address::read(path) {
        return Ok(Some(day));
    }
    let led = at(ctx, path)?;
    Ok(led.map(|led| {
        let name = said::called(&led.event, Some(&led.one).filter(|_| led.is_to_a_time));
        match &led.goes {
            Some(goes) => format!("{name} → {}", said::goes(&led.one, goes)),
            None => name,
        }
    }))
}

fn glance(ctx: &QueryCtx, path: &[String]) -> Result<Option<Glance>, Error> {
    let led = at(ctx, path)?.filter(|led| led.is_on() && led.goes.is_none());
    Ok(led.map(|led| Glance {
        words: said::when(&led.one),
        mark: GlanceMark::Rests,
        who: Vec::new(),
    }))
}

fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some(led) = at(ctx, path)? else {
        return Ok(None);
    };
    let is_off_since = led.is_off_since();
    let changed = led.one.row.as_ref().map(|row| row.changed.at);
    let changed = changed.unwrap_or(led.event.row.stretched);
    if led.proposed(ctx).is_some() {
        let on = On::Accounts(led.hosts(ctx)?);
        return Ok(Some(Standing {
            stage: Stage::Waiting { on },
            since: changed,
        }));
    }
    if led.is_there() {
        return Ok(Some(Standing {
            stage: Stage::Over {
                word: MOVED_THERE.to_owned(),
                tone: Tone::Good,
            },
            since: changed,
        }));
    }
    let Led { event, one, .. } = led;
    let now = of_moment(ctx.env().time);
    let over = |word: &str, tone: Tone| Stage::Over {
        word: word.to_owned(),
        tone,
    };
    let gone_since = is_off_since.or((!one.is_on()).then(|| event.gone_since(&one)));
    if let Some(since) = gone_since {
        return Ok(Some(Standing {
            stage: over(CALLED_OFF, Tone::Quiet),
            since,
        }));
    }
    let mut seen = Seen::default();
    if let Some(due) = seen.due(ctx, &event, &one)? {
        let since = due.marked.map_or(event.row.stretched, |marked| marked.at);
        return Ok(due.stands.read().map(|stage| Standing { stage, since }));
    }
    let seats = seats(ctx, event.id)?;
    let stage = match ended::is_over(ctx, &mut seen, &event, &one, &seats)? {
        true => over(OVER, Tone::Quiet),
        false if shown::has_begun(ctx, &event, &one)? => Stage::UnderWay,
        false => Stage::Unstarted {
            word: TO_COME.to_owned(),
        },
    };
    let since = moment(one.span.from.min(now));
    Ok(Some(Standing { stage, since }))
}

/// Nothing ends a wait at a proposal, which is a link alone: what comes of it is announced at its time.
fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    if matches!(Address::read(path), Some(Address::To { .. })) {
        return Ok(None);
    }
    match at(ctx, path)? {
        Some(led) => ended::of_a_wait(ctx, &led.event, &led.one, led.is_to_a_time),
        None => Ok(None),
    }
}

/// Moves a time to where it was proposed.
fn takes_it(ctx: &QueryCtx, event: EventId, goes: &Occasion) -> LinkAction {
    let (starts, ends) = (goes.span.starts, goes.span.ends);
    let moved = Moved {
        event,
        time: goes.time,
        starts: starts.to_string(),
        ends: (ends != starts).then(|| ends.to_string()),
        zone: goes.zone.clone(),
    };
    LinkAction {
        label: "Move it".to_owned(),
        sends: vec![LinkOp {
            program: ctx.env().program.to_string(),
            op: abi::encode(&Op::Move { moves: vec![moved] }),
        }],
    }
}

/// Yes, Maybe and No, for one who is in it and hasn't answered. Where a path proposes another time, the move
/// there, for whoever asked others to it.
fn actions(
    ctx: &QueryCtx,
    path: &[String],
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let Some(led) = at(ctx, path)?.filter(Led::is_on) else {
        return Ok(Vec::new());
    };
    if led.goes.is_some() {
        let is_asked = led.hosts(ctx)?.contains(&reader);
        let goes = led.proposed(ctx).filter(|_| is_asked);
        let takes_it = goes.map(|goes| takes_it(ctx, led.event.id, goes));
        return Ok(takes_it.into_iter().collect());
    }
    let is_of_one = led.is_to_a_time && !led.event.is_single();
    let Led { event, one, .. } = led;
    let seat = SEATS.get(ctx, &(event.id, reader))?;
    let Some(seat) = seat.filter(|seat| seat.work().is_none()) else {
        return Ok(Vec::new());
    };
    let key = (event.id, one.time.rule, one.time.n, reader);
    let said = ANSWERS.get(ctx, &key)?.or(seat.answer);
    let is_past = one.span.to < of_moment(ctx.env().time);
    if said.is_some() || is_past {
        return Ok(Vec::new());
    }
    let answers = [
        ("Yes", Answer::Yes),
        ("Maybe", Answer::Maybe),
        ("No", Answer::No),
    ];
    let action = |(label, answer): (&str, Answer)| LinkAction {
        label: label.to_owned(),
        sends: vec![LinkOp {
            program: ctx.env().program.to_string(),
            op: abi::encode(&Op::Answer {
                event: event.id,
                time: is_of_one.then_some(one.time),
                answer,
            }),
        }],
    };
    Ok(answers.into_iter().map(action).collect())
}

fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    match Address::read(path) {
        // a day and the form lead to no thing that is kept
        Some(Address::Day(_) | Address::New(_)) => Ok(Some(Thing::default())),
        Some(address) => {
            let event = address.event().map(|event| Timed::find(ctx, event));
            let event = event.transpose()?.flatten();
            Ok(event.map(|event| {
                let path = telling::path(event.id, None);
                let thing = Thing::named(path, said::title(&event));
                match event.row.is_private() {
                    true => thing,
                    false => thing.found(),
                }
            }))
        }
        None => Ok(None),
    }
}

/// The events whose title has every word of a text, the last as the start of one, the newest first. A
/// text without a word finds none.
fn titled(ctx: &QueryCtx, text: &str) -> Result<Vec<EventId>, Error> {
    let words = filed::words(text);
    let last = text.to_lowercase();
    let last = last
        .rsplit(store::found::is_between_words)
        .find(|word| !word.is_empty())
        .unwrap_or_default()
        .to_owned();
    if last.is_empty() {
        return Ok(Vec::new());
    }
    let starting = ::program::Range::prefix(CALLED.starting(&last));
    let named = CALLED.scan(ctx, starting)?.into_iter().map(|(_, id)| id);
    let mut ids: Vec<EventId> = named.collect();
    ids.sort_unstable_by(|one, other| other.cmp(one));
    ids.dedup();
    ids.retain(|id| {
        let mut others = words.iter().filter(|word| **word != last);
        others.all(|word| CALLED.has(ctx, &(word.clone(), *id)))
    });
    Ok(ids)
}

fn found(ctx: &QueryCtx, text: &str, page: &PageRequest) -> Result<PageResponse<FoundLink>, Error> {
    let ids = titled(ctx, text)?;
    let scope = PageRequest::scope_of(&("links-found", text));
    let page = page.listing(ctx, scope)?.slice(&ids)?;
    let links = page.try_map(|id| {
        let event = Timed::get(ctx, id)?;
        let one = event.nearest(ctx)?;
        let path = telling::path(id, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        Ok::<_, Error>(FoundLink {
            address: ducklink::path(&ctx.env().program, &path).unwrap_or_default(),
            name: said::title(&event),
            beside: one.map(|one| said::when(&one)).unwrap_or_default(),
            by: FoundBy::Name,
        })
    })?;
    Ok(links)
}

/// The same events as `found`, each as it stands on the days.
fn find(
    ctx: &QueryCtx,
    text: &str,
    zone: &recurring::Zone,
    page: &PageRequest,
) -> Result<PageRows<Open<Shown>>, Error> {
    let ids = titled(ctx, text)?;
    let scope = PageRequest::scope_of(&("find", text, zone.name()));
    let page = page.listing(ctx, scope)?.slice(&ids)?;
    let mut seen = Seen::default();
    let reader = Reader::at_a_glance(zone, &[]);
    let mut items = Vec::with_capacity(page.items.len());
    for id in page.items {
        let event = Timed::get(ctx, id)?;
        if let Some(one) = event.nearest(ctx)? {
            items.push(shown::shown(ctx, &mut seen, &event, &one, &reader)?.into());
        }
    }
    Ok(PageRows {
        items,
        next: page.next,
    })
}

/// The times of an event from now on, or back from the one that is on or comes next.
fn times(
    ctx: &QueryCtx,
    id: EventId,
    ahead: bool,
    zone: &recurring::Zone,
    page: PageRequest,
) -> Result<PageRows<Open<Shown>>, Error> {
    let event = Timed::get(ctx, id)?;
    let scope = PageRequest::scope_of(&("times", id, ahead, zone.name()));
    let listing = page.listing(ctx, scope)?;
    let past = listing
        .after()
        .and_then(|past| abi::decode::<(i64, Time)>(past).ok());
    let limit = listing.limit() as usize;
    let now = of_moment(ctx.env().time);
    let times = match ahead {
        true => ahead_of(ctx, &event, past.map_or(now, |past| past.0), limit)?,
        false => back_from(ctx, &event, past.map(|past| past.0), limit)?,
    };
    let is_new = |one: &Occasion| {
        past.is_none_or(|(at, time)| match ahead {
            true => (one.span.from, one.time) > (at, time),
            false => (one.span.from, one.time) < (at, time),
        })
    };
    let mut times: Vec<Occasion> = times.into_iter().filter(is_new).collect();
    let has_more = times.len() > limit;
    times.truncate(limit);
    let next = times.last().filter(|_| has_more);
    let next = next.map(|last| abi::encode(&(last.span.from, last.time)));
    let mut seen = Seen::default();
    let reader = Reader::at_a_glance(zone, &[]);
    let shown = times
        .iter()
        .map(|one| shown::shown(ctx, &mut seen, &event, one, &reader).map(Open::from));
    let shown = shown.collect::<Result<Vec<_>, _>>()?;
    Ok(listing.page(shown, next).into())
}

fn ahead_of(ctx: &QueryCtx, event: &Timed, at: i64, limit: usize) -> Result<Vec<Occasion>, Error> {
    let there = event.by_rule(ctx, at, i64::MAX);
    let there = there.filter(|one| one.as_ref().is_ok_and(is_there));
    let mut times = there.take(limit + 2).collect::<Result<Vec<_>, _>>()?;
    let elsewhere = event.elsewhere(ctx)?.into_iter();
    times.extend(elsewhere.filter(|one| one.span.to >= at && is_there(one)));
    times.sort_by_key(|one| (one.span.from, one.time));
    Ok(times)
}

fn is_there(one: &Occasion) -> bool {
    one.stands != crate::Stands::NoLonger
}

/// The newest first: the one that is on or comes next, and those before it.
fn back_from(
    ctx: &QueryCtx,
    event: &Timed,
    past: Option<i64>,
    limit: usize,
) -> Result<Vec<Occasion>, Error> {
    let nearest = event.nearest(ctx)?;
    let from = past.or(nearest.as_ref().map(|one| one.span.from));
    let Some(from) = from else {
        return Ok(Vec::new());
    };
    let mut times: Vec<Occasion> = Vec::new();
    for pattern in event.patterns.iter().rev() {
        let mut of_it = 0;
        for time in pattern.back_from(from).take(LOOKED_BACK as usize) {
            let one = event.occasion(ctx, time)?;
            if let Some(one) = one.filter(|one| is_there(one) && !one.is_moved()) {
                times.push(one);
                of_it += 1;
            }
            if of_it > limit + 1 {
                break;
            }
        }
    }
    times.extend(event.by_themselves(ctx)?.into_iter().filter(is_there));
    times.retain(|one| one.span.from <= from);
    times.sort_by_key(|one| std::cmp::Reverse((one.span.from, one.time)));
    Ok(times)
}

fn people(
    ctx: &QueryCtx,
    event: EventId,
    page: &PageRequest,
) -> Result<PageRows<Open<Seat>>, Error> {
    let page = page.bounded(SEATED as u64 * 4);
    let seats = SEATS.range_of(ctx, &event, &page)?;
    let seats = seats.try_map(|((_, account), row)| shown::seat(ctx, account, row))?;
    Ok(seats.into())
}

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Days {
            from,
            to,
            zone,
            of,
            lists,
            page,
        } => {
            let wanted = days::Wanted {
                from,
                to,
                zone,
                of,
                lists,
            };
            Reply::Days(days::answer(ctx, wanted, page)?)
        }
        Query::Event { event } => {
            let event = Timed::find(ctx, event)?;
            let event = event.map(|event| shown::event(ctx, &event)).transpose()?;
            Reply::Event(event.map(Open::from))
        }
        Query::Whole {
            event,
            time,
            zone: of,
        } => {
            let Some(event) = Timed::find(ctx, event)? else {
                return Ok(Reply::Whole(None));
            };
            let own = event.pattern()?.when.zone.clone();
            let zone = match of.or(own) {
                Some(of) => zone(&of)?,
                None => Zone::utc(),
            };
            let one = match time {
                Some(time) => event.occasion(ctx, time)?,
                None => event.nearest(ctx)?,
            };
            let whole = one.map(|one| shown::whole(ctx, &event, &one, &zone));
            Reply::Whole(whole.transpose()?.map(Open::from))
        }
        Query::Times {
            event,
            ahead,
            zone: of,
            page,
        } => Reply::Times(times(ctx, event, ahead, &zone(&of)?, page)?),
        Query::People { event, page } => Reply::People(people(ctx, event, &page)?),
        Query::Free {
            people,
            minutes,
            from,
            to,
            zone,
            open,
            close,
            weekends,
            page,
        } => {
            let asked = free::Asked {
                people,
                minutes,
                from,
                to,
                zone,
                open,
                close,
                weekends,
            };
            Reply::Free(free::answer(ctx, asked, &page)?)
        }
        Query::Zones { ahead, at } => Reply::Zones(Open::from(Zones {
            names: match ahead {
                Some(ahead) => recurring::zones::alike(ahead, of_moment(at)),
                None => recurring::zones::all().collect(),
            }
            .into_iter()
            .map(str::to_owned)
            .collect(),
            release: recurring::zones::release().to_owned(),
        })),
        Query::Lists { page } => Reply::Lists(listed::lists(ctx, &page)?),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| preview(ctx, path))?)
        }
        Query::LinkActions { path, reader } => Reply::LinkActions(actions(ctx, &path, reader)?),
        Query::LinkStandings(ask) => {
            let standings = store::standings::answer(ctx, ask, |path| standing(ctx, path))?;
            Reply::LinkStandings(standings)
        }
        Query::LinkThings(ask) => {
            Reply::LinkThings(store::things::answer(ctx, ask, |path| thing(ctx, path))?)
        }
        Query::LinksFound(ask) => {
            let found = store::found::answer(ctx, ask, |text, page| found(ctx, text, &page))?;
            Reply::LinksFound(found)
        }
        Query::Shifts { to } => Reply::Shifts(joined::shifts(ctx, to)?),
        Query::ClockOf { account } => Reply::ClockOf(ZONES.get(ctx, &account)?),
        Query::Pasted { words, reader } => Reply::Pasted(listed::pasted(ctx, &words, reader)?),
        Query::LinkGlances(ask) => {
            Reply::LinkGlances(store::glance::answer(ctx, ask, |path| glance(ctx, path))?)
        }
        Query::LinkEnds(ask) => {
            Reply::LinkEnds(store::ends::answer(ctx, ask, |path| end(ctx, path))?)
        }
        Query::Find {
            text,
            zone: of,
            page,
        } => Reply::Found(find(ctx, &text, &zone(&of)?, &page)?),
    })
}
