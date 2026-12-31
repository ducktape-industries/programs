//! A conversation left idle with a large context compacts shortly before its provider's prompt
//! cache expires, so the input that wakes it caches a summary instead of the whole context. Where the
//! account that holds it takes no more, another would read all of it anew for the summary, so it is left.
use ::program::{Ctx, EntryId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::Provider;
use scheduler_role::When;
use store::{Map, Set};

use crate::agents::thread;
use crate::state::{ASKED, CURRENT, PREFERRED};
use crate::under_way::UNDER_WAY_IN;
use crate::{Asking, Context, OwnRun, ThreadRow};

const AHEAD_OF_EXPIRY_MS: u64 = 5 * 60 * 1000;
pub(crate) const IDLE_COMPACTION_TOKENS: u64 = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct IdleCheck {
    pub booked: u64,
    pub booked_time: u64,
    pub entry: EntryId,
}

pub(crate) const CHECKS: Map<u64, IdleCheck> = Map::new("idle-check/");
pub(crate) const DUE: Set<u64> = Set::new("idle-compaction-due/");

pub(crate) fn due(ctx: &QueryCtx, id: u64) -> bool {
    DUE.has(ctx, &id)
}

pub(crate) fn ended(ctx: &ExecCtx, id: u64) {
    DUE.remove(ctx, &id);
}

pub(crate) fn again(ctx: &ExecCtx, id: u64) {
    DUE.insert(ctx, &id);
}

pub(crate) async fn arm(ctx: &Ctx, id: u64) -> Result<(), Error> {
    if CHECKS.get(ctx, &id)?.is_some() {
        return Ok(());
    }
    let Some(lifetime) = idle_for(ctx, &thread(ctx, id)?)? else {
        return Ok(());
    };
    let Some(started) = last_model_call(ctx, id)? else {
        return Ok(());
    };
    let compact_from = compact_from(started, lifetime);
    let window_passed = ctx.env().time >= compact_from;
    if window_passed {
        return Ok(());
    }
    book(ctx, id, compact_from).await;
    Ok(())
}

fn compact_from(started: u64, lifetime: u64) -> u64 {
    started.saturating_add(lifetime.saturating_sub(AHEAD_OF_EXPIRY_MS))
}

pub(crate) async fn checked(ctx: &Ctx, id: u64, entry: Option<EntryId>) -> Result<(), Error> {
    let Some(check) = CHECKS.get(ctx, &id)? else {
        return Ok(());
    };
    let its_own = entry == Some(check.entry);
    if !its_own {
        return Ok(());
    }
    CHECKS.remove(ctx, &id);
    let Some(lifetime) = idle_for(ctx, &thread(ctx, id)?)? else {
        return Ok(());
    };
    let Some(started) = last_model_call(ctx, id)? else {
        return Ok(());
    };
    let compact_from = compact_from(started, lifetime);
    if ctx.env().time >= compact_from {
        DUE.insert(ctx, &id);
        return Ok(());
    }
    book(ctx, id, compact_from).await;
    Ok(())
}

async fn book(ctx: &Ctx, id: u64, time: u64) {
    let wake = OwnRun::Wake { thread: id };
    let Ok(entry) = crate::own_runs::book(ctx, When::Time(time), wake).await else {
        return;
    };
    let check = IdleCheck {
        booked: ctx.env().height,
        booked_time: ctx.env().time,
        entry,
    };
    CHECKS.put(ctx, &id, &check);
}

pub(crate) fn last_model_call(ctx: &QueryCtx, id: u64) -> Result<Option<u64>, Error> {
    let started = |purpose| -> Result<Option<u64>, Error> {
        let clock = crate::threads::clock(ctx, id, purpose)?;
        Ok(clock.and_then(|clock| clock.started))
    };
    Ok(started("")?.max(started("summary")?))
}

fn idle_for(ctx: &QueryCtx, row: &ThreadRow) -> Result<Option<u64>, Error> {
    let open = !row.closed;
    let at_rest = row.asking == Asking::Idle;
    let no_call_running = crate::gather::no_call_runs(ctx, row)?;
    let nothing_unseen = !row.due();
    let nothing_held = row.held == 0;
    let large =
        matches!(row.context, Context::Measured(tokens) if tokens >= IDLE_COMPACTION_TOKENS);
    let work_is_under_way = !UNDER_WAY_IN
        .scan(ctx, UNDER_WAY_IN.prefix_of(&row.id).limit(1))?
        .is_empty();
    let a_stream_is_watched = !crate::threads::streams(ctx, row.id)?.is_empty();
    let bound_to_a_place = !row.place.is_empty();
    let the_agents_current = CURRENT.get(ctx, &row.agent)? == Some(row.id);
    let changing_model = crate::model_change::active(ctx, row.id)?;
    let failing = crate::failures::unresolved(ctx, row)?;
    let passed_over = crate::optional_compaction::passed_over(ctx, row.id)?;
    let would_end_the_same = failing || passed_over;
    let quiet = open && at_rest && no_call_running && nothing_unseen && nothing_held;
    let woken_later =
        work_is_under_way || a_stream_is_watched || bound_to_a_place || the_agents_current;
    let compacts = quiet && large && woken_later && !changing_model && !would_end_the_same;
    let Some(lane) = ASKED.get(ctx, &row.id)?.filter(|_| compacts) else {
        return Ok(None);
    };
    let word = &lane.provider;
    let known = crate::model_program::of_its_latest_call(ctx, row.id, word, row.agent)?;
    let answered_by = PREFERRED.get(ctx, &row.id)?.map(|(_, account)| account);
    let is_taken_there = |known: &Provider| match (&known.takes.0, &answered_by) {
        (Some(takes), Some(account)) => takes.contains(account),
        _ => true,
    };
    Ok(known
        .filter(is_taken_there)
        .and_then(|known| known.remembers))
}
