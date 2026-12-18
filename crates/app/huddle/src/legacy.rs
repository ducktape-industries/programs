//! The calls the code before this one left open. It judged a call by a seat clock; this code by
//! Join and Leave alone. Each such call is judged once by that clock, at the time of the first op
//! this code applied, then ended or carried on with those its clock still heard in it.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::rules::{close, stand};
use crate::state::{ASKS, CALLS, CARRIED, MIGRATED, PUBLIC, SEEN, SWITCHED, WAITS};
use crate::{Asking, Call, OLD_CLOCK_SECONDS};

pub(crate) struct Settle {
    id: String,
    left: Left,
}

enum Left {
    No,
    Ends { call: Call, at: u64 },
    Carried { call: Call, unheard: Vec<u64> },
}

pub(crate) fn switch(ctx: &ExecCtx, now: u64) -> Result<(), Error> {
    if SWITCHED.get(ctx)?.is_none() {
        SWITCHED.put(ctx, &now);
    }
    Ok(())
}

pub(crate) fn over(ctx: &QueryCtx, id: &str, call: &Call, now: u64) -> Result<bool, Error> {
    match left_open(ctx, id, call)? {
        true => clock_over(ctx, id, call, judged_at(ctx, now)?),
        false => Ok(call.over()),
    }
}

pub(crate) fn present(ctx: &QueryCtx, id: &str, call: &Call, now: u64) -> Result<usize, Error> {
    match left_open(ctx, id, call)? {
        true => Ok(heard(ctx, id, call, judged_at(ctx, now)?)?.len()),
        false => Ok(call.joined.len()),
    }
}

pub(crate) fn settle(
    ctx: &QueryCtx,
    id: &str,
    call: Call,
    now: u64,
) -> Result<(Call, Settle), Error> {
    let id = id.to_owned();
    if !left_open(ctx, &id, &call)? {
        let left = Left::No;
        return Ok((call, Settle { id, left }));
    }
    let at = judged_at(ctx, now)?;
    let over = clock_over(ctx, &id, &call, at)?;
    let heard = heard(ctx, &id, &call, at)?;
    if over || heard.is_empty() {
        let mut judged = call.clone();
        judged.ended = Some(at);
        let left = Left::Ends { call, at };
        return Ok((judged, Settle { id, left }));
    }
    let unheard: Vec<u64> = call
        .joined
        .iter()
        .copied()
        .filter(|account| !heard.contains(account))
        .collect();
    let mut judged = call;
    judged.joined = heard;
    let left = Left::Carried {
        call: judged.clone(),
        unheard,
    };
    Ok((judged, Settle { id, left }))
}

impl Settle {
    pub(crate) fn keep(self, ctx: &ExecCtx) -> Result<(), Error> {
        let Settle { id, left } = self;
        match left {
            Left::No => return Ok(()),
            Left::Ends { mut call, at } => close(ctx, &id, &mut call, at)?,
            Left::Carried { call, unheard } => {
                for account in unheard {
                    stand(ctx, &id, &call, account);
                }
                CALLS.put(ctx, &id, &call);
                CARRIED.insert(ctx, &id);
            }
        }
        forget_clock(ctx, &id)
    }
}

pub(crate) fn migrate(ctx: &ExecCtx, limit: u64, now: u64) -> Result<(), Error> {
    let after = MIGRATED.get(ctx)?;
    let walked = CALLS.batch(ctx, after.as_deref(), limit)?;
    for (id, call) in &walked.rows {
        let (_, settled) = settle(ctx, id, call.clone(), now)?;
        settled.keep(ctx)?;
        forget_clock(ctx, id)?;
    }
    if let Some((id, _)) = walked.rows.last() {
        MIGRATED.put(ctx, &CALLS.key(id));
    }
    ctx.set_return_data(abi::encode(&walked.next.is_none()));
    Ok(())
}

fn judged_at(ctx: &QueryCtx, now: u64) -> Result<u64, Error> {
    Ok(SWITCHED.get(ctx)?.unwrap_or(now))
}

fn left_open(ctx: &QueryCtx, id: &str, call: &Call) -> Result<bool, Error> {
    let switched = SWITCHED.get(ctx)?;
    let started_before_switch = switched.is_none_or(|switched| call.started < switched);
    let carried = CARRIED.has(ctx, &id.to_owned());
    Ok(call.ended.is_none() && started_before_switch && !carried)
}

fn clock_over(ctx: &QueryCtx, id: &str, call: &Call, at: u64) -> Result<bool, Error> {
    let heard = heard(ctx, id, call, at)?.len();
    if PUBLIC.has(ctx, &id.to_owned()) {
        return Ok(heard == 0);
    }
    let asks = ASKS.scan(ctx, ASKS.prefix_of(&id.to_owned()))?;
    let rung_or_knocking = asks.iter().any(|(_, ask)| ask.asking != Asking::LetIn);
    let waited_out = WAITS
        .get(ctx, &id.to_owned())?
        .is_none_or(|until| at >= until);
    Ok(heard < 2 && !rung_or_knocking && waited_out)
}

fn heard(ctx: &QueryCtx, id: &str, call: &Call, at: u64) -> Result<Vec<u64>, Error> {
    let mut heard = Vec::new();
    for account in &call.joined {
        let seen = SEEN
            .get(ctx, &(id.to_owned(), *account))?
            .unwrap_or(call.started);
        if at < seen + OLD_CLOCK_SECONDS {
            heard.push(*account);
        }
    }
    Ok(heard)
}

fn forget_clock(ctx: &ExecCtx, id: &str) -> Result<(), Error> {
    for ((_, account), _) in SEEN.scan(ctx, SEEN.prefix_of(&id.to_owned()))? {
        SEEN.remove(ctx, &(id.to_owned(), account));
    }
    WAITS.remove(ctx, &id.to_owned());
    Ok(())
}
