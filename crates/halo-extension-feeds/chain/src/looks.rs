//! A look at an address: handed to the computer that has the fewest in hand, of those that read for
//! who asked, and booked again each time. One that its computer has not answered by the next time
//! goes to another, and stays with the silent one's count until it says what it came to. What a look
//! came to moves how its feed stands: one that is not whole shows there, a second in a row is told.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply as Sent, not_found};
use abi::role::halo::{MAX_PAGE, PlacementId};
use awaits_contract::{Ends as _, WorkEnd};

use crate::state::{FEEDS, HANDED, HOLDS, LOOKED, LOOKS, NEWS, SAMPLES, TOLD};
use crate::{
    Address, DAY, Feed, FeedId, Got, Handed, Kept, Look, LookFor, MINUTE, Op, Reached, Source,
    State, Why, landing,
};

type Node = Vec<u8>;

fn reads_for(ctx: &QueryCtx, slot: PlacementId, address: &Address) -> Result<bool, Error> {
    let terms = halo_queue::terms_of(ctx, slot)?;
    let mut asked = std::iter::once(address.by).chain(address.taught_by);
    Ok(asked.all(|account| terms.takes(&[], Some(account))))
}

fn freest(ctx: &QueryCtx, feed: FeedId, address: &Address) -> Result<Option<Node>, Error> {
    let mut freest: Option<((u64, PlacementId), Node)> = None;
    let mut after = None;
    loop {
        let (slots, next) = halo_queue::slots(ctx, after, MAX_PAGE)?;
        for slot in slots {
            let has_yet_to_answer = HANDED.has(ctx, &(slot.node.clone(), feed));
            let may_read = !has_yet_to_answer && reads_for(ctx, slot.id, address)?;
            if !may_read {
                continue;
            }
            let holds = HOLDS.get(ctx, &slot.node)?.unwrap_or(0);
            let place = (holds, slot.id);
            if freest.as_ref().is_none_or(|(least, _)| place < *least) {
                freest = Some((place, slot.node));
            }
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(freest.map(|(_, node)| node)),
        }
    }
}

/// Hands a feed's address to a computer, or answers that none reads it.
fn handed(ctx: &ExecCtx, feed: &Feed) -> Result<bool, Error> {
    let Source::Read(address) = &feed.source else {
        return Ok(false);
    };
    let Some(node) = freest(ctx, feed.id, address)? else {
        return Ok(false);
    };
    let is_for = match (&feed.state, address.read) {
        (State::Reading, _) => LookFor::ASample,
        (_, None) => LookFor::ItsBeginning,
        (_, Some(_)) => LookFor::WhatMoved,
    };
    let look = Look {
        n: LOOKED.get(ctx)?.unwrap_or(0) + 1,
        node: node.clone(),
        since: ctx.env().time,
        is_for,
    };
    LOOKED.put(ctx, &look.n);
    LOOKS.put(ctx, &feed.id, &look);
    let in_hand = HOLDS.get(ctx, &node)?.unwrap_or(0) + 1;
    HOLDS.put(ctx, &node, &in_hand);
    let handed = Handed {
        look,
        address: address.address.clone(),
        recipe: address.recipe.clone(),
        holes: address.holes.clone(),
        always: address.always.clone(),
        newest: address.newest.clone(),
        tag: address.tag.clone(),
    };
    HANDED.put(ctx, &(node, feed.id), &handed);
    Ok(true)
}

/// Has a feed read now. Its row is the caller's to keep.
pub(crate) fn hand(ctx: &ExecCtx, feed: &mut Feed) -> Result<(), Error> {
    match handed(ctx, feed)? {
        true => Ok(()),
        false => missed(ctx, feed, Why::NoComputer),
    }
}

/// Has another computer read what one has in hand already, where there is another.
pub(crate) fn hand_to_another(ctx: &ExecCtx, feed: &Feed) -> Result<(), Error> {
    handed(ctx, feed).map(drop)
}

fn let_go(ctx: &ExecCtx, node: &Node, feed: FeedId) -> Result<(), Error> {
    HANDED.remove(ctx, &(node.clone(), feed));
    match HOLDS.get(ctx, node)?.unwrap_or(0) {
        0 | 1 => HOLDS.remove(ctx, node),
        more => HOLDS.put(ctx, node, &(more - 1)),
    }
    Ok(())
}

/// Takes back the look a feed waits for, so nothing it comes to counts.
pub(crate) fn take_back(ctx: &ExecCtx, feed: FeedId) -> Result<(), Error> {
    if let Some(look) = LOOKS.get(ctx, &feed)? {
        LOOKS.remove(ctx, &feed);
        let_go(ctx, &look.node, feed)?;
    }
    Ok(())
}

/// Books the next look at a feed. Any booked before it finds that its time is another and does nothing.
fn book(ctx: &ExecCtx, feed: FeedId, address: &mut Address, at: u64) -> Result<(), Error> {
    address.next = Some(at);
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_contract::Op::ScheduleAt {
        time: at,
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Due { feed }),
    };
    ctx.emit(scheduler, &booked, Sent::None);
    Ok(())
}

pub(crate) fn book_next(ctx: &ExecCtx, feed: &mut Feed) -> Result<(), Error> {
    let Source::Read(address) = &mut feed.source else {
        return Ok(());
    };
    let at = ctx.env().time + u64::from(address.every) * MINUTE;
    book(ctx, feed.id, address, at)
}

pub(crate) fn due(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    let Some(mut feed) = FEEDS.get(ctx, &id)? else {
        return Ok(());
    };
    let Source::Read(address) = &feed.source else {
        return Ok(());
    };
    let its_time_came = address.next.is_some_and(|next| next <= ctx.env().time);
    let is_due = its_time_came && feed.state.is_read_on();
    if !is_due {
        return Ok(());
    }
    book_next(ctx, &mut feed)?;
    match LOOKS.get(ctx, &id)? {
        Some(Look { node, since, .. }) => {
            missed(ctx, &mut feed, Why::ComputerSilent { node, since })?;
            hand_to_another(ctx, &feed)?;
        }
        None => hand(ctx, &mut feed)?,
    }
    FEEDS.put(ctx, &id, &feed);
    Ok(())
}

pub(crate) fn read(ctx: &ExecCtx, id: FeedId, look: u64, got: Got) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let in_hand = HANDED.get(ctx, &(node.clone(), id))?;
    if in_hand.is_none_or(|handed| handed.look.n != look) {
        return Err(not_found(format!(
            "node {} has no look {look} at feed {id} in hand",
            abi::hex(&node)
        )));
    }
    let goes_on = matches!(got, Got::Things { end: None, .. });
    if !goes_on {
        let_go(ctx, &node, id)?;
    }
    let is_waited_for = LOOKS.get(ctx, &id)?.is_some_and(|waited| waited.n == look);
    if !is_waited_for {
        return Ok(());
    }
    if !goes_on {
        LOOKS.remove(ctx, &id);
    }
    let mut feed = crate::state::feed(ctx, id)?;
    match got {
        Got::Sample { recipe, sample } => {
            if let Source::Read(address) = &mut feed.source {
                address.recipe = Some(*recipe);
            }
            SAMPLES.put(ctx, &id, &sample);
            feed.state = State::Asked;
            let read =
                WorkEnd::done("It reads: look at its Sample, then Confirm what each part is");
            ctx.end(&id, read.at(landing::address(ctx, &[id])))?;
        }
        Got::Things { things, end } => {
            let last_look = match &feed.source {
                Source::Read(address) => address.read,
                Source::Brought => None,
            };
            landing::land(ctx, &mut feed, things, last_look)?;
            if let Some(reached) = end {
                read_whole(ctx, &mut feed, reached)?;
            }
        }
        Got::Failed(why) => missed(ctx, &mut feed, why)?,
        Got::GivenBack => hand(ctx, &mut feed)?,
    }
    FEEDS.put(ctx, &id, &feed);
    Ok(())
}

fn read_whole(ctx: &ExecCtx, feed: &mut Feed, reached: Reached) -> Result<(), Error> {
    let Source::Read(address) = &mut feed.source else {
        return Ok(());
    };
    let is_its_beginning = address.read.is_none();
    if is_its_beginning {
        address.always = reached.always;
        TOLD.put(ctx, &feed.id, &feed.steps);
    }
    address.read = Some(ctx.env().time);
    address.newest = reached.newest.or(address.newest.take());
    address.tag = reached.tag;
    match &feed.state {
        State::Stopped(_) => {
            NEWS.insert(ctx, &feed.id);
            book_next(ctx, feed)?;
        }
        State::Failing(_) => NEWS.insert(ctx, &feed.id),
        State::Reading | State::Asked | State::Unread(_) | State::Following { .. } => {}
    }
    feed.state = State::Following { trouble: None };
    landing::tell_apart(ctx, feed)
}

/// Moves how a feed stands by a look that was not whole.
fn missed(ctx: &ExecCtx, feed: &mut Feed, why: Why) -> Result<(), Error> {
    let now = ctx.env().time;
    let (is_told, since) = match &feed.state {
        State::Reading | State::Asked | State::Unread(_) => {
            let unread = WorkEnd::failed(why.said()).at(landing::address(ctx, &[feed.id]));
            feed.state = State::Unread(why);
            return ctx.end(&feed.id, unread);
        }
        State::Following { trouble: None } => {
            wait_as_asked(ctx, feed, &why)?;
            feed.state = State::Following { trouble: Some(why) };
            return Ok(());
        }
        State::Following { trouble: Some(_) } => (true, now),
        State::Failing(kept) => (!why.may_pass(), kept.since),
        State::Stopped(kept) => {
            let since = kept.since;
            feed.state = State::Stopped(Kept { since, why });
            return Ok(());
        }
    };
    wait_as_asked(ctx, feed, &why)?;
    feed.state = match why.may_pass() {
        true => State::Failing(Kept { since, why }),
        false => State::Stopped(Kept { since, why }),
    };
    if let (State::Stopped(_), Source::Read(address)) = (&feed.state, &mut feed.source) {
        address.next = None;
    }
    if is_told {
        NEWS.insert(ctx, &feed.id);
        landing::tell_apart(ctx, feed)?;
    }
    Ok(())
}

/// Puts the next look off to the time a server asks for, and never past a day.
fn wait_as_asked(ctx: &ExecCtx, feed: &mut Feed, why: &Why) -> Result<(), Error> {
    let (Why::AskedToWait { until, .. }, Source::Read(address)) = (why, &mut feed.source) else {
        return Ok(());
    };
    let now = ctx.env().time;
    let at = (*until).min(now + DAY);
    let is_past_its_time = address.next.is_none_or(|next| next < at);
    match is_past_its_time {
        true => book(ctx, feed.id, address, at),
        false => Ok(()),
    }
}

pub(crate) async fn lost(ctx: &Ctx, node: Node, limit: u64) -> Result<(), Error> {
    let (left, more) = match halo_queue::placed_on(ctx, &node)? {
        Some(_) => (Vec::new(), false),
        None => {
            let limit = limit.clamp(1, MAX_PAGE.into());
            let mut held = HANDED.scan(ctx, HANDED.prefix_of(&node).limit(limit + 1))?;
            let more = held.len() as u64 > limit;
            held.truncate(limit as usize);
            (held, more)
        }
    };
    for ((node, id), handed) in left {
        let_go(ctx, &node, id)?;
        let is_waited_for = LOOKS
            .get(ctx, &id)?
            .is_some_and(|waited| waited.n == handed.look.n);
        if !is_waited_for {
            continue;
        }
        LOOKS.remove(ctx, &id);
        let mut feed = crate::state::feed(ctx, id)?;
        hand(ctx, &mut feed)?;
        FEEDS.put(ctx, &id, &feed);
    }
    halo_queue::lost_on(ctx, more, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&more));
    Ok(())
}

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
}
