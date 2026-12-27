//! A conversation left idle with a large context compacts shortly before its provider's prompt
//! cache expires, so the input that wakes it caches a summary instead of the whole context.
use ::program::{Cause, Ctx, EntryId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::When;
use store::{Map, Set};

use crate::agents::thread;
use crate::state::{ASKED, CURRENT};
use crate::under_way::UNDER_WAY_IN;
use crate::{Asking, Context, OwnRun, ThreadRow};

const ANTHROPIC_CACHE_LIFETIME_MS: u64 = 60 * 60 * 1000;
const OPENAI_CACHE_LIFETIME_MS: u64 = 30 * 60 * 1000;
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
    started.saturating_add(lifetime - AHEAD_OF_EXPIRY_MS)
}

pub(crate) async fn checked(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let Some(check) = CHECKS.get(ctx, &id)? else {
        return Ok(());
    };
    let own = matches!(ctx.env().cause, Cause::Scheduled { entry } if entry == check.entry);
    if !own {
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

fn last_model_call(ctx: &QueryCtx, id: u64) -> Result<Option<u64>, Error> {
    let started = |purpose| -> Result<Option<u64>, Error> {
        let clock = crate::threads::clock(ctx, id, purpose)?;
        Ok(clock.and_then(|clock| clock.started))
    };
    Ok(started("")?.max(started("summary")?))
}

fn cache_lifetime(provider: &str) -> Option<u64> {
    match provider {
        model_wire::anthropic::PROVIDER => Some(ANTHROPIC_CACHE_LIFETIME_MS),
        model_wire::codex::PROVIDER => Some(OPENAI_CACHE_LIFETIME_MS),
        _ => None,
    }
}

fn idle_for(ctx: &QueryCtx, row: &ThreadRow) -> Result<Option<u64>, Error> {
    let open = !row.closed;
    let at_rest = row.asking == Asking::Idle;
    let no_call_running = row.open_calls == 0;
    let nothing_unseen = !row.due();
    let nothing_held = row.held == 0;
    let large =
        matches!(row.context, Context::Measured(tokens) if tokens >= IDLE_COMPACTION_TOKENS);
    let lifetime = ASKED
        .get(ctx, &row.id)?
        .and_then(|lane| cache_lifetime(&lane.provider));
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
    Ok(lifetime.filter(|_| compacts))
}
