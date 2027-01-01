//! At each judging, keep an alarm with whoever answered it or is looking into it here. Otherwise give each
//! available account one turn, in order. A new question starts after everything already said in this place.
use ::program::within::ask_where_known;
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use agents_trait::{ActivityState, Followed, Op, Query, Reply, Which};
use messaging_trait::Address;

use crate::figures::EVERY;
use crate::state::{ASKED, Asked};
use crate::{Firing, PageRequest, Trigger, accounts, talked, telling};

pub(crate) const TIME_TO_ANSWER: u64 = 3 * EVERY;

fn next(
    ctx: &QueryCtx,
    trigger: &Trigger,
    holder: AccountNumber,
    passed: &[AccountNumber],
) -> Result<Option<AccountNumber>, Error> {
    let setter = trigger.set.by;
    let other = trigger.terms.wake.iter().copied().chain([setter]);
    let left: Vec<_> = other
        .filter(|who| *who != holder && !passed.contains(who))
        .collect();
    accounts::first_woken(ctx, &left, setter)
}

fn newest(ctx: &QueryCtx, firing: &Firing) -> Result<u64, Error> {
    if messaging_trait::seated(ctx).is_none() {
        return Ok(0);
    }
    let heads = messaging_trait::heads(ctx, vec![talked::resource(ctx, firing)])?;
    Ok(heads.first().and_then(|head| head.newest).unwrap_or(0))
}

pub(crate) fn ask(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &Firing,
) -> Result<Option<AccountNumber>, Error> {
    if firing.found.is_some() {
        return Ok(None);
    }
    let key = (firing.trigger, firing.n);
    let mut asked = ASKED.get(ctx, &key)?.unwrap_or_default();
    let follows = next(ctx, trigger, firing.holder, &asked.passed)?;
    if firing.said > 0 {
        asked.through = newest(ctx, firing).unwrap_or(asked.through);
    }
    asked.due = Some(ctx.env().time.saturating_add(TIME_TO_ANSWER));
    ASKED.put(ctx, &key, &asked);
    Ok(follows)
}

fn working(ctx: &QueryCtx, firing: &Firing) -> Result<bool, Error> {
    let Some(link) = telling::link(ctx, firing.trigger, firing.n) else {
        return Ok(false);
    };
    let at = Query::At {
        which: Which::Link(link),
        page: PageRequest::every(),
    };
    let Some(Reply::At(work)) = ask_where_known::<Op>(ctx, &at)? else {
        return Ok(false);
    };
    if work.next.is_some() {
        return Ok(true);
    }
    let mut of = Vec::new();
    for row in work.items {
        let Some(one) = row.read() else {
            return Ok(true);
        };
        if one.agent != firing.holder {
            continue;
        }
        if one.waits_on.is_some() {
            return Ok(true);
        }
        if one.is_at_work {
            of.push(Followed::by_its_turn(one.conversation));
        }
    }
    if of.is_empty() {
        return Ok(false);
    }
    let expected = of.len();
    let Some(Reply::Now(now)) = ask_where_known::<Op>(ctx, &Query::Now { of })? else {
        return Ok(true);
    };
    if now.len() != expected {
        return Ok(true);
    }
    Ok(now.iter().any(|row| {
        let Some(one) = row.read() else { return true };
        let moving = matches!(
            one.does,
            Some(
                ActivityState::Preparing
                    | ActivityState::Answering
                    | ActivityState::Tools
                    | ActivityState::Waiting
            )
        );
        moving && one.unanswered.is_none()
    }))
}

fn silent(ctx: &QueryCtx, firing: &Firing, asked: &mut Asked) -> Result<bool, Error> {
    let last = newest(ctx, firing)?;
    if last > asked.through {
        let at = Address::of(talked::resource(ctx, firing));
        let first = Some(asked.through + 1);
        let said =
            messaging_trait::messages(ctx, at, first, None, PageRequest::first(store::LISTED))?;
        for word in said.items {
            if word.seq <= asked.through {
                continue;
            }
            asked.through = word.seq;
            let reply = !word.deleted
                && word.notice().is_none()
                && word.author == Principal::Account(firing.holder);
            if reply {
                asked.due = None;
                return Ok(false);
            }
        }
        if asked.through < last {
            return Ok(false);
        }
    }
    if working(ctx, firing)? {
        asked.due = Some(ctx.env().time.saturating_add(TIME_TO_ANSWER));
        return Ok(false);
    }
    Ok(true)
}

pub(crate) fn available(
    ctx: &QueryCtx,
    trigger: &Trigger,
    firing: &Firing,
) -> Result<Option<AccountNumber>, Error> {
    let key = (firing.trigger, firing.n);
    let asked = ASKED.get(ctx, &key)?.unwrap_or_default();
    next(ctx, trigger, firing.holder, &asked.passed)
}

pub(crate) fn passes(
    ctx: &ExecCtx,
    trigger: &Trigger,
    firing: &Firing,
) -> Result<Option<AccountNumber>, Error> {
    if firing.found.is_some() {
        return Ok(None);
    }
    let key = (firing.trigger, firing.n);
    let mut asked = ASKED.get(ctx, &key)?.unwrap_or_else(|| Asked {
        due: Some(firing.since.saturating_add(TIME_TO_ANSWER)),
        ..Asked::default()
    });
    if asked.due.is_none_or(|due| due > ctx.env().time) {
        return Ok(None);
    }
    let Some(other) = next(ctx, trigger, firing.holder, &asked.passed)? else {
        return Ok(None);
    };
    let before = asked.clone();
    let passes = silent(ctx, firing, &mut asked).unwrap_or(false);
    let first_miss = passes && !asked.passed.contains(&firing.holder);
    if first_miss {
        asked.passed.push(firing.holder);
    }
    if asked != before {
        ASKED.put(ctx, &key, &asked);
    }
    Ok(passes.then_some(other))
}
