//! What new harness code picks up. As it lands it notes the block, and from the next one on it wakes
//! each conversation whose turn, call, stream, picture or voice the old code left under way, a page a
//! block (`Op::PickUp`), whether or not anyone writes to an agent and however many there are. The
//! last goes on with what the old code left unheard (`unheard.rs`).
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, all, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::When;
use store::{Batch, Item, LISTED};

use crate::agents::thread;
use crate::state::{
    CALLS, EVERY_THREAD_SWEPT, HEARING, LOOKING, MODEL_ASKS, OPEN_BY_AGENT, THREADS,
};
use crate::threads::{ASKING, ASKING_KEPT, asking_kept, note_call, streams};
use crate::{Asking, CallState, OwnRun, ThreadRow, apart, own_runs};

/// The block the code that runs landed in, none where no code ran before it.
pub(crate) const SINCE: Item<u64> = Item::new("code-since");

pub const PICKING_UP: Item<PickingUp> = Item::new("picking-up");

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Among {
    Asked,
    Streaming,
    Calling,
    Looking,
    Asking,
    Hearing,
    Unheard,
}

impl Among {
    fn next(self) -> Option<Among> {
        match self {
            Among::Asked => Some(Among::Streaming),
            Among::Streaming => Some(Among::Calling),
            Among::Calling => Some(Among::Looking),
            Among::Looking => Some(Among::Hearing),
            Among::Hearing => Some(Among::Asking),
            Among::Asking => Some(Among::Unheard),
            Among::Unheard => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PickingUp {
    since: u64,
    among: Among,
    after: Option<Vec<u8>>,
    page: u64,
    booked: bool,
}

pub(crate) fn landed(ctx: &ExecCtx) -> Result<(), Error> {
    crate::providers::forget_unreported(ctx)?;
    let since = ctx.env().height;
    SINCE.put(ctx, &since);
    let from = PickingUp {
        since,
        among: Among::Asked,
        after: None,
        page: LISTED,
        booked: false,
    };
    PICKING_UP.put(ctx, &from);
    Ok(())
}

pub(crate) fn begins(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some(at) = PICKING_UP.get(ctx)?.filter(|at| !at.booked) {
        own_runs::follow(ctx, OwnRun::PickUp { since: at.since });
        PICKING_UP.put(ctx, &PickingUp { booked: true, ..at });
    }
    Ok(())
}

/// The block before which whatever is under way is the old code's.
pub(crate) fn since(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(SINCE.get(ctx)?.unwrap_or(0))
}

pub(crate) async fn pick_up(ctx: &Ctx, since: u64) -> Result<(), Error> {
    if !own_runs::is_one(ctx) {
        return Err(unauthorized(
            "harness picks up what its old code left only as its own run",
        ));
    }
    match under_way(ctx, since)? {
        Some(at) if at.among == Among::Unheard => {
            finish(ctx)?;
            crate::unheard::go_on(ctx, since).await
        }
        Some(at) => page(ctx, at).await,
        None => Ok(()),
    }
}

pub(crate) async fn refused(ctx: &Ctx, since: u64, why: String) -> Result<(), Error> {
    let Some(mut at) = under_way(ctx, since)? else {
        return Ok(());
    };
    if at.among == Among::Unheard {
        crate::unheard::let_go(ctx, since)?;
        return finish(ctx);
    }
    if at.page == 1 {
        let (ids, next) = candidates(ctx, &at, 1)?;
        for id in ids {
            crate::resume::unwoken(ctx, id, None, why.clone()).await?;
        }
        let Some(passed) = past(at, next) else {
            return finish(ctx);
        };
        at = passed;
    }
    at.page = 1;
    book(ctx, at).await
}

pub(crate) async fn unbooked(ctx: &Ctx) -> Result<(), Error> {
    match PICKING_UP.get(ctx)?.filter(|at| !at.booked) {
        Some(at) => book(ctx, at).await,
        None => Ok(()),
    }
}

fn under_way(ctx: &QueryCtx, since: u64) -> Result<Option<PickingUp>, Error> {
    Ok(PICKING_UP.get(ctx)?.filter(|at| at.since == since))
}

async fn page(ctx: &Ctx, from: PickingUp) -> Result<(), Error> {
    let mut wakes = BTreeSet::new();
    let mut left = from.page;
    let mut at = Some(from);
    while let Some(here) = at
        .clone()
        .filter(|at| left > 0 && at.among != Among::Unheard)
    {
        let (ids, next) = candidates(ctx, &here, left)?;
        left -= ids.len() as u64;
        for id in ids {
            if cut_off(ctx, &here, id)? {
                wakes.insert(id);
            }
        }
        at = past(here, next);
    }
    let next = ctx.env().height.saturating_add(1);
    let booked = all((wakes.iter()).map(|id| {
        let wake = OwnRun::Wake { thread: *id };
        own_runs::book(ctx, When::Height(next), wake)
    }))
    .await;
    for (id, booked) in wakes.into_iter().zip(booked) {
        if booked.is_err() {
            crate::unbooked::WAKES.insert(ctx, &id);
        }
    }
    let nothing_left = match &at {
        Some(at) => at.among == Among::Unheard && !crate::unheard::any_left(ctx, at.since)?,
        None => true,
    };
    match at.filter(|_| !nothing_left) {
        Some(at) => book(ctx, at).await,
        None => finish(ctx),
    }
}

fn past(at: PickingUp, next: Option<Vec<u8>>) -> Option<PickingUp> {
    let among = match &next {
        Some(_) => at.among,
        None => at.among.next()?,
    };
    Some(PickingUp {
        among,
        after: next,
        ..at
    })
}

async fn book(ctx: &Ctx, at: PickingUp) -> Result<(), Error> {
    let run = OwnRun::PickUp { since: at.since };
    let booked = own_runs::book_next(ctx, run).await.is_ok();
    PICKING_UP.put(ctx, &PickingUp { booked, ..at });
    Ok(())
}

fn finish(ctx: &ExecCtx) -> Result<(), Error> {
    founded(ctx);
    PICKING_UP.remove(ctx);
    Ok(())
}

/// From here on each conversation is noted as it opens and as it moves, so none has to be looked for.
pub(crate) fn founded(ctx: &ExecCtx) {
    ASKING_KEPT.put(ctx, &true);
    EVERY_THREAD_SWEPT.put(ctx, &true);
}

fn swept(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(EVERY_THREAD_SWEPT.get(ctx)?.unwrap_or(false))
}

fn candidates(
    ctx: &QueryCtx,
    at: &PickingUp,
    limit: u64,
) -> Result<(Vec<u64>, Option<Vec<u8>>), Error> {
    let after = at.after.as_deref();
    let numbered = |(_, newest): (u64, u64)| u64::MAX - newest;
    Ok(match at.among {
        Among::Asked => ids(apart::ASKS.batch(ctx, after, limit)?, |id| id),
        Among::Streaming => ids(apart::STREAMS.batch(ctx, after, limit)?, |(id, _)| id),
        Among::Calling => {
            let calling = apart::WITH_OPEN_CALLS.batch(ctx, after, limit)?;
            ids(calling, |id| id)
        }
        Among::Looking => ids(LOOKING.batch(ctx, after, limit)?, |id| id),
        Among::Hearing => ids(HEARING.batch(ctx, after, limit)?, |(id, _)| id),
        Among::Asking => match (asking_kept(ctx)?, swept(ctx)?) {
            (true, _) => ids(ASKING.batch(ctx, after, limit)?, numbered),
            (false, true) => ids(OPEN_BY_AGENT.pairs().batch(ctx, after, limit)?, numbered),
            (false, false) => ids(THREADS.batch(ctx, after, limit)?, |id| id),
        },
        Among::Unheard => (Vec::new(), None),
    })
}

fn ids<K, V>(batch: Batch<K, V>, id: impl Fn(K) -> u64) -> (Vec<u64>, Option<Vec<u8>>) {
    let ids = batch.rows.into_iter().map(|(key, _)| id(key));
    (ids.collect(), batch.next)
}

fn cut_off(ctx: &ExecCtx, at: &PickingUp, id: u64) -> Result<bool, Error> {
    let mut row = thread(ctx, id)?;
    let noted_first = at.among == Among::Asking && !asking_kept(ctx)?;
    if noted_first {
        apart::join(ctx, id)?;
    }
    if crate::external::is_external(ctx, id) {
        return Ok(false);
    }
    let read_first = noted_first && !swept(ctx)?;
    if read_first {
        recounted(ctx, &mut row)?;
        crate::sessions::listed(ctx, &row)?;
    }
    let before = MODEL_ASKS
        .get(ctx, &id)?
        .is_none_or(|asked| asked.made < at.since);
    let asked_before = row.asking != Asking::Idle && before;
    let listened = !streams(ctx, id)?.is_empty();
    let unfinished = row.open_calls > 0;
    let looking = LOOKING.has(ctx, &id);
    let hearing = !HEARING
        .scan(ctx, HEARING.prefix_of(&id).limit(1))?
        .is_empty();
    Ok(asked_before || listened || unfinished || looking || hearing)
}

fn recounted(ctx: &ExecCtx, row: &mut ThreadRow) -> Result<(), Error> {
    let mut open = 0;
    for ((_, call), kept) in CALLS.scan(ctx, CALLS.prefix_of(&row.id))? {
        let runs = matches!(
            kept.state,
            CallState::Showing | CallState::Relaying | CallState::Writing
        );
        open += u32::from(runs);
        if kept.state == CallState::Relaying {
            note_call(ctx, row.id, &call, |open| open.relays = true);
        }
    }
    row.open_calls = open;
    THREADS.put(ctx, &row.id, row);
    Ok(())
}
