//! What new harness code picks up. Its first run notes the block and wakes each conversation whose
//! turn, call, stream, picture or voice the old code left under way, as many as one page holds; the
//! rest follow a page a block (`Op::PickUp`), so however many are under way a run stays small, and
//! the last goes on with what the old code left unheard (`unheard.rs`).
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, all, unauthorized};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::When;
use store::{Batch, Item, LISTED};

use crate::agents::thread;
use crate::schema::code_of;
use crate::state::{
    CALLS, EVERY_THREAD_SWEPT, HEARING, LOOKING, MODEL_ASKS, OPEN_BY_AGENT, RUNNING, STREAMING,
    THREADS, WITH_OPEN_CALLS,
};
use crate::threads::{ASKING, ASKING_KEPT, asking_kept};
use crate::{Asking, CallState, OwnRun, ThreadRow, own_runs};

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

pub(crate) async fn switched(ctx: &Ctx) -> Result<Option<u64>, Error> {
    let Ok(code) = code_of(ctx, &ctx.env().program) else {
        return Ok(None);
    };
    let same_code = RUNNING.get(ctx)?.filter(|(running, _)| *running == code);
    if let Some((_, since)) = same_code {
        return Ok(Some(since));
    }
    let since = ctx.env().height;
    crate::providers::forget_unreported(ctx)?;
    RUNNING.put(ctx, &(code, since));
    let from = PickingUp {
        since,
        among: Among::Asked,
        after: None,
        page: LISTED,
        booked: false,
    };
    page(ctx, from).await?;
    Ok(Some(since))
}

pub(crate) async fn pick_up(ctx: &Ctx, since: u64) -> Result<(), Error> {
    if !crate::calls::booked_by_harness(ctx) {
        return Err(unauthorized(
            "harness picks up what its old code left only as its own scheduled run",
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
            crate::resume::unwoken(ctx, id, why.clone())?;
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
    ASKING_KEPT.put(ctx, &true);
    EVERY_THREAD_SWEPT.put(ctx, &true);
    PICKING_UP.remove(ctx);
    Ok(())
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
        Among::Asked => ids(MODEL_ASKS.batch(ctx, after, limit)?, |id| id),
        Among::Streaming => ids(STREAMING.batch(ctx, after, limit)?, |(id, _)| id),
        Among::Calling => ids(WITH_OPEN_CALLS.batch(ctx, after, limit)?, |id| id),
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
        crate::threads::note(ctx, &row);
    }
    if crate::external::is_external(ctx, id) {
        return Ok(false);
    }
    let read_first = noted_first && !swept(ctx)?;
    if read_first {
        recounted(ctx, &mut row)?;
        crate::sessions::listed(ctx, &row)?;
    }
    let before = crate::resume::asked_at(ctx, id)?.is_none_or(|(made, _)| made < at.since);
    let asked_before = row.asking != Asking::Idle && before;
    let listened = !STREAMING
        .scan(ctx, STREAMING.prefix_of(&id).limit(1))?
        .is_empty();
    let unfinished = row.open_calls > 0;
    let looking = LOOKING.has(ctx, &id);
    let hearing = !HEARING
        .scan(ctx, HEARING.prefix_of(&id).limit(1))?
        .is_empty();
    Ok(asked_before || listened || unfinished || looking || hearing)
}

fn recounted(ctx: &ExecCtx, row: &mut ThreadRow) -> Result<(), Error> {
    let calls = CALLS.scan(ctx, CALLS.prefix_of(&row.id))?.into_iter();
    let open = calls.filter(|(_, call)| {
        matches!(
            call.state,
            CallState::Showing | CallState::Relaying | CallState::Writing
        )
    });
    row.open_calls = open.count().try_into().unwrap_or(u32::MAX);
    match row.open_calls {
        0 => WITH_OPEN_CALLS.remove(ctx, &row.id),
        _ => WITH_OPEN_CALLS.insert(ctx, &row.id),
    }
    THREADS.put(ctx, &row.id, row);
    Ok(())
}
