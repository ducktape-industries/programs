//! What came of a feed: each thing's newest under the id its service gives it, a step for each move
//! worth telling, and the telling itself. That runs apart, some moves at a time, so what whoever
//! hears of them spends never undoes what a computer read.
use ::program::{Error, ExecCtx, QueryCtx, Range, Reply as Sent, unexpected_reply};
use subscriptions_contract::{Announced, Query as Hearing, Reply as Heard};

use crate::state::{AHEAD, FEEDS, LEAVING, MOVED, NEWS, NUMBERS, THINGS, TOLD};
use crate::{
    Clock, DAY, FAILS, Feed, FeedId, Held, LEFT, Move, Op, PageRequest, READS_AGAIN, STOPPED,
    State, Thing, When,
};

const TOLD_AT_ONCE: u64 = 8;
const SWEPT_AT_ONCE: u64 = 20;

fn ahead(feed: FeedId, held: &Held) -> Option<(FeedId, u64, u64)> {
    let at = held.thing.at.as_ref().filter(|_| !held.thing.over)?;
    Some((feed, at.stands_at()?, held.n))
}

fn keep(ctx: &ExecCtx, feed: FeedId, before: Option<&Held>, held: &Held) {
    if let Some(before) = before.and_then(|before| ahead(feed, before)) {
        AHEAD.remove(ctx, &before);
    }
    if let Some(ahead) = ahead(feed, held) {
        AHEAD.insert(ctx, &ahead);
    }
    THINGS.put(ctx, &(feed, held.n), held);
}

/// Whether a thing a feed has not had is no news: all that its first look brings, and after that
/// what its service had well before the last one.
fn was_there(thing: &Thing, last_look: Option<u64>) -> bool {
    let Some(last_look) = last_look else {
        return true;
    };
    let created = thing.created.as_ref().and_then(When::stands_at);
    created.is_some_and(|created| created.saturating_add(DAY) < last_look)
}

/// Keeps what came to a feed. `last_look` is when it was last read whole, none for its first time.
pub(crate) fn land(
    ctx: &ExecCtx,
    feed: &mut Feed,
    things: Vec<Thing>,
    last_look: Option<u64>,
) -> Result<(), Error> {
    let time = ctx.env().time;
    for thing in things {
        let thing = thing.kept();
        let named = (feed.id, thing.id.clone());
        let held = match NUMBERS.get(ctx, &named)? {
            Some(n) => THINGS.get(ctx, &(feed.id, n))?,
            None => None,
        };
        let Some(held) = held else {
            feed.things += 1;
            feed.steps += 1;
            let came = Held {
                n: feed.things,
                step: feed.steps,
                time,
                was_there: was_there(&thing, last_look),
                thing,
                was: None,
            };
            NUMBERS.put(ctx, &named, &came.n);
            MOVED.put(ctx, &(feed.id, came.step), &came.n);
            keep(ctx, feed.id, None, &came);
            continue;
        };
        if held.thing == thing {
            continue;
        }
        let now = match thing.moved_from(&held.thing, time) {
            true => {
                feed.steps += 1;
                MOVED.remove(ctx, &(feed.id, held.step));
                MOVED.put(ctx, &(feed.id, feed.steps), &held.n);
                Held {
                    n: held.n,
                    step: feed.steps,
                    time,
                    thing,
                    was: Some(held.thing.clone()),
                    was_there: held.was_there,
                }
            }
            false => Held {
                thing,
                ..held.clone()
            },
        };
        keep(ctx, feed.id, Some(&held), &now);
    }
    Ok(())
}

pub(crate) fn tell_apart(ctx: &ExecCtx, feed: &Feed) -> Result<(), Error> {
    let told = TOLD.get(ctx, &feed.id)?.unwrap_or(0);
    let has_news = told < feed.steps || NEWS.has(ctx, &feed.id);
    if has_news {
        run_apart(ctx, &Op::Tell { feed: feed.id });
    }
    Ok(())
}

pub(crate) fn sweep_apart(ctx: &ExecCtx, feed: FeedId) {
    run_apart(ctx, &Op::Sweep { feed });
}

fn run_apart(ctx: &ExecCtx, op: &Op) {
    let me = ctx.env().program.clone();
    scheduler_contract::run_apart(ctx, me, abi::encode(op));
}

pub(crate) fn tell(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    let Some(feed) = FEEDS.get(ctx, &id)? else {
        return Ok(());
    };
    if NEWS.has(ctx, &id) {
        NEWS.remove(ctx, &id);
        tell_how_it_stands(ctx, &feed);
    }
    let told = TOLD.get(ctx, &id)?.unwrap_or(0);
    let untold = Range::new(
        MOVED.key(&(id, told.saturating_add(1))),
        MOVED.prefix_of(&id).end,
    );
    let moves = MOVED.scan(ctx, untold.limit(TOLD_AT_ONCE))?;
    let Some(((_, last), _)) = moves.last() else {
        return Ok(());
    };
    TOLD.put(ctx, &id, last);
    if *last < feed.steps {
        run_apart(ctx, &Op::Tell { feed: id });
    }
    for (_, n) in moves {
        let held = THINGS.get(ctx, &(id, n))?;
        if let Some(held) = held.filter(|held| held.came_to() != Move::Found) {
            tell_a_move(ctx, id, &held);
        }
    }
    Ok(())
}

fn tell_how_it_stands(ctx: &ExecCtx, feed: &Feed) {
    let (kind, text, asks) = match &feed.state {
        State::Failing(kept) => (FAILS, kept.why.said(), true),
        State::Stopped(kept) => (STOPPED, kept.why.said(), true),
        State::Following { .. } => (READS_AGAIN, "It reads again.".to_owned(), false),
        State::Reading | State::Asked | State::Unread(_) => return,
    };
    announce(
        ctx,
        &[feed.id],
        Announced {
            asks,
            event: abi::encode(&feed.state),
            ..of(kind, text)
        },
    );
}

fn tell_a_move(ctx: &ExecCtx, feed: FeedId, held: &Held) {
    let this_year = Clock::at(ctx.env().time).year;
    let move_ = held.came_to();
    announce(
        ctx,
        &[feed, held.n],
        Announced {
            settles: move_ == Move::Ended,
            closed: held.thing.over,
            event: abi::encode(held),
            ..of(move_.word(), held.told(this_year))
        },
    );
}

fn of(kind: &str, text: String) -> Announced {
    Announced {
        addresses: Vec::new(),
        kind: kind.to_owned(),
        by: None,
        text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    }
}

/// The address of a feed, or of one of its things.
pub(crate) fn address(ctx: &QueryCtx, path: &[u64]) -> Option<String> {
    let path: Vec<String> = path.iter().map(u64::to_string).collect();
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(&ctx.env().program, &path)
}

fn announce(ctx: &ExecCtx, path: &[u64], announced: Announced) {
    let role = subscriptions_contract::seated(ctx.env());
    let (Some(role), Some(address)) = (role, address(ctx, path)) else {
        return;
    };
    let announced = Announced {
        addresses: vec![address],
        ..announced
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(role, &announce, Sent::Wanted);
}

/// Whether anyone hears of exactly this, as a task that waits on it does.
fn is_heard_of(ctx: &QueryCtx, path: &[u64]) -> Result<bool, Error> {
    let role = subscriptions_contract::seated(ctx.env());
    let Some((role, address)) = role.zip(address(ctx, path)) else {
        return Ok(false);
    };
    let page = PageRequest::first(1);
    match ctx.query(&role, &Hearing::Subscribers { address, page })? {
        Heard::Subscribers(page) => Ok(!page.items.is_empty()),
        other => Err(unexpected_reply(&role, "Subscribers", &other)),
    }
}

/// Takes away what came of a feed that is followed no more, and says so once for the feed. Of its
/// things it says so only where someone hears exactly that one, or a room that hears the feed would
/// be told of each.
pub(crate) fn sweep(ctx: &ExecCtx, id: FeedId) -> Result<(), Error> {
    let Some(feed) = LEAVING.get(ctx, &id)? else {
        return Ok(());
    };
    let swept = THINGS.scan(ctx, THINGS.prefix_of(&id).limit(SWEPT_AT_ONCE))?;
    if swept.is_empty() {
        LEAVING.remove(ctx, &id);
        let left = Announced {
            closed: true,
            ..of(LEFT, format!("{} is followed no more.", feed.name))
        };
        announce(ctx, &[id], left);
        return Ok(());
    }
    for (key, held) in swept {
        THINGS.remove(ctx, &key);
        NUMBERS.remove(ctx, &(id, held.thing.id.clone()));
        MOVED.remove(ctx, &(id, held.step));
        if let Some(ahead) = ahead(id, &held) {
            AHEAD.remove(ctx, &ahead);
        }
        let ends_a_wait = !held.thing.over && is_heard_of(ctx, &[id, held.n])?;
        if ends_a_wait {
            // Its name goes with it, and no link to it says one any more.
            let named = held.thing.called();
            let nothing_more = format!(
                "{named}: nothing more comes of it here, since {} is followed no more.",
                feed.name
            );
            let left = Announced {
                settles: true,
                closed: true,
                ..of(LEFT, nothing_more)
            };
            announce(ctx, &[id, held.n], left);
        }
    }
    sweep_apart(ctx, id);
    Ok(())
}

pub(crate) fn thing_at(ctx: &QueryCtx, feed: FeedId, n: u64) -> Result<Option<Held>, Error> {
    match FEEDS.has(ctx, &feed) {
        true => THINGS.get(ctx, &(feed, n)),
        false => Ok(None),
    }
}
