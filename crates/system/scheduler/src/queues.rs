//! Whose run is next on a network where a block may end before everything due has run. Each account
//! has a queue of its own for what it booked by height and one for what it booked by time, the oldest
//! first, and the queues take turns: one whose run is over stands behind every other that has a run
//! due. So what one account booked makes nobody else wait longer than a turn of its own.
//!
//! The kernel can be done with a run and fail to have its end kept, by too large a receipt. Such a run
//! still waits, so the turns go on past it, and the first run to end in a later block moves it behind
//! in its queue (`settle`). Until then it and what stands behind it come once no turn is left
//! (`comes_last`). So it holds up neither the other accounts nor the rest of its own.
//!
//! Rows leave these tables at the front, and a removed row stays in the store until its files are
//! merged. So nothing here is looked for from the front of a table: `HEADS` names the oldest of each
//! queue, and `Given` how far the turns and the runs that came were read.
use program::{AccountNumber, Error, ExecCtx, QueryCtx, Range, corrupt};

use crate::state::{
    AHEAD, BY_HEIGHT, BY_TIME, Comes, DUE, GIVEN, HEADS, NOTED, Noted, QUEUED, QUEUES, Queued,
    START, TIMED, TURNS,
};
use crate::{EntryId, When};

const COME_AT_ONCE: u64 = 16;
const NOTED_AT_ONCE: u64 = 50;

/// The account that books: none for the validators' vote.
pub(crate) fn of_sender(ctx: &QueryCtx) -> Option<AccountNumber> {
    ctx.env().sender.as_ref()?.account()
}

pub(crate) fn of_entry(ctx: &QueryCtx, id: EntryId) -> Result<Option<AccountNumber>, Error> {
    Ok(QUEUED.get(ctx, &id)?.and_then(|queued| queued.account))
}

/// A time that is over already is the next block's, never that of the block it is booked in.
pub(crate) fn by_time(ctx: &QueryCtx, time: u64) -> Comes {
    let env = ctx.env();
    match time > env.time {
        true => (BY_TIME, time),
        false => (BY_HEIGHT, env.height.saturating_add(1)),
    }
}

fn now(ctx: &QueryCtx, clock: u8) -> u64 {
    let env = ctx.env();
    match clock {
        BY_HEIGHT => env.height,
        _ => env.time,
    }
}

pub(crate) fn join(
    ctx: &ExecCtx,
    id: EntryId,
    account: Option<AccountNumber>,
    comes: Comes,
) -> Result<(), Error> {
    let nothing_is_noted = NOTED.get(ctx)?.is_none();
    if nothing_is_noted {
        return Ok(());
    }
    let (clock, at) = comes;
    QUEUES.insert(ctx, &(account, clock, at, id));
    let queued = Queued {
        account,
        comes,
        turn: None,
    };
    QUEUED.put(ctx, &id, &queued);
    let queue = (account, clock);
    match HEADS.get(ctx, &queue)? {
        Some(head) if head < (at, id) => Ok(()),
        Some((later, behind)) => {
            AHEAD.remove(ctx, &(clock, later, behind));
            leads(ctx, queue, (at, id))
        }
        None => leads(ctx, queue, (at, id)),
    }
}

/// Entry `id` ran or was cancelled. Its queue goes to the end of the turns either way, or one that
/// cancels each run of its own from within would keep its place for ever.
pub(crate) fn leave(ctx: &ExecCtx, id: EntryId) -> Result<(), Error> {
    let (Some(noted), Some(queued)) = (NOTED.get(ctx)?, QUEUED.get(ctx, &id)?) else {
        return Ok(());
    };
    let Queued {
        account,
        comes: (clock, at),
        turn,
    } = queued;
    let queue = (account, clock);
    let place = (account, clock, at, id);
    QUEUED.remove(ctx, &id);
    QUEUES.remove(ctx, &place);
    match turn {
        Some(turn) => TURNS.remove(ctx, &turn),
        None => AHEAD.remove(ctx, &(clock, at, id)),
    }
    if noted == Noted::All {
        give_turns_to_all_that_came(ctx)?;
    }
    let led = HEADS.get(ctx, &queue)? == Some((at, id));
    if !led {
        return Ok(());
    }
    let behind = QUEUES.prefix_of(&queue).after(QUEUES.key(&place));
    match QUEUES.scan(ctx, behind.limit(1))?.pop() {
        Some((_, _, at, id)) => leads(ctx, queue, (at, id)),
        None => {
            HEADS.remove(ctx, &queue);
            Ok(())
        }
    }
}

/// `head` is the oldest of `queue` now: it has its turn, or waits until it has come.
fn leads(
    ctx: &ExecCtx,
    queue: (Option<AccountNumber>, u8),
    head: (u64, EntryId),
) -> Result<(), Error> {
    let (_, clock) = queue;
    let (at, id) = head;
    HEADS.put(ctx, &queue, &head);
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    let has_come = head <= given.came[usize::from(clock)];
    match has_come {
        true => give_a_turn(ctx, id),
        false => {
            AHEAD.insert(ctx, &(clock, at, id));
            Ok(())
        }
    }
}

fn give_turns_to_all_that_came(ctx: &ExecCtx) -> Result<(), Error> {
    for clock in [BY_HEIGHT, BY_TIME] {
        let through = GIVEN.get(ctx)?.unwrap_or_default().came[usize::from(clock)];
        let everything = (now(ctx, clock), EntryId::MAX);
        if through == everything {
            continue;
        }
        let came = ahead_that_came(ctx, through, clock, COME_AT_ONCE)?;
        let full = came.len() as u64 == COME_AT_ONCE;
        let last = came.last().filter(|_| full).copied();
        for (at, id) in came {
            AHEAD.remove(ctx, &(clock, at, id));
            give_a_turn(ctx, id)?;
        }
        GIVEN.update(ctx, |given| {
            given.came[usize::from(clock)] = last.unwrap_or(everything);
        })?;
    }
    Ok(())
}

fn ahead_that_came(
    ctx: &QueryCtx,
    (at, id): (u64, EntryId),
    clock: u8,
    limit: u64,
) -> Result<Vec<(u64, EntryId)>, Error> {
    let came = Range {
        end: AHEAD.prefix_of(&(clock, now(ctx, clock))).end,
        ..AHEAD.prefix_of(&clock)
    };
    let since = came.after(AHEAD.key(&(clock, at, id))).limit(limit);
    let came = AHEAD.scan(ctx, since)?.into_iter();
    Ok(came.map(|(_, at, id)| (at, id)).collect())
}

fn give_a_turn(ctx: &ExecCtx, id: EntryId) -> Result<(), Error> {
    let turn = GIVEN.update(ctx, |given| given.last += 1)?.last;
    TURNS.put(ctx, &turn, &id);
    let queued = QUEUED.get(ctx, &id)?;
    let queued = queued.ok_or_else(|| {
        corrupt(
            QUEUED.prefix(),
            &QUEUED.key(&id),
            "it leads a queue it is not in",
        )
    })?;
    let queued = Queued {
        turn: Some(turn),
        ..queued
    };
    QUEUED.put(ctx, &id, &queued);
    Ok(())
}

/// The kernel ran the entry at `place`. One without a turn comes after all that had one before it ran,
/// and before those that the run itself brought one. So both are read before anything moves.
pub(crate) fn had_its_turn(ctx: &ExecCtx, place: (When, EntryId)) -> Result<(), Error> {
    let (_, id) = place;
    let queued = QUEUED.get(ctx, &id)?;
    let came_last = comes_last(ctx, id)?;
    settle(ctx)?;
    if let Some(queued) = queued {
        GIVEN.update(ctx, |given| {
            given.had = given.had.max(queued.turn.unwrap_or(given.by_then));
            if came_last {
                given.came_last = Some(place);
            }
        })?;
    }
    Ok(())
}

pub(crate) fn has_ended(ctx: &ExecCtx) -> Result<(), Error> {
    GIVEN.update(ctx, |given| given.by_then = given.last)?;
    Ok(())
}

/// What still waits with a turn that an earlier block went past was run there and its end not kept: it
/// comes again as one booked for the next block. A block's own turns say nothing yet, since a page
/// runs in another order than theirs.
fn settle(ctx: &ExecCtx) -> Result<(), Error> {
    let block = ctx.env().height;
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    if given.block == block {
        return Ok(());
    }
    let passed = Range {
        end: Some(TURNS.key(&given.had.saturating_add(1))),
        ..TURNS.prefix_of(&()).after(TURNS.key(&given.settled))
    };
    let passed = TURNS.scan(ctx, passed.limit(COME_AT_ONCE))?;
    let full = passed.len() as u64 == COME_AT_ONCE;
    let last = passed.last().filter(|_| full).map(|(turn, _)| *turn);
    for (_, id) in passed {
        let account = of_entry(ctx, id)?;
        leave(ctx, id)?;
        join(ctx, id, account, (BY_HEIGHT, block.saturating_add(1)))?;
    }
    GIVEN.update(ctx, |now| {
        now.block = block;
        now.came_last = None;
        now.settled = last.unwrap_or(given.had);
    })?;
    Ok(())
}

pub(crate) fn are_whole(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(NOTED.get(ctx)? == Some(Noted::All))
}

/// Whether entry `id` came and no turn will reach it: it stands behind another of its queue, or a run
/// of an earlier block had a later turn than its own.
pub(crate) fn comes_last(ctx: &QueryCtx, id: EntryId) -> Result<bool, Error> {
    let Some(queued) = QUEUED.get(ctx, &id)? else {
        return Ok(false);
    };
    let (clock, at) = queued.comes;
    let has_come = at <= now(ctx, clock);
    let leads = HEADS.get(ctx, &(queued.account, clock))? == Some((at, id));
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    let had_in_an_earlier_block = given.block != ctx.env().height;
    let was_passed = queued.turn.is_some_and(|turn| turn <= given.had) && had_in_an_earlier_block;
    Ok(has_come && (!leads || was_passed))
}

/// The last run of this block that came last and ended. What comes last goes on past it, though it is
/// gone: from the front again, each run whose end is not kept would run once more for each that is.
pub(crate) fn came_last(ctx: &QueryCtx) -> Result<Option<(When, EntryId)>, Error> {
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    let in_this_block = given.block == ctx.env().height;
    Ok(given.came_last.filter(|_| in_this_block))
}

/// The head whose turn it is once the kernel is done with `after`: by turn, and then those that came
/// and have none yet. Each is past the one before it, whether that one's end was kept or not.
pub(crate) fn next(ctx: &QueryCtx, after: Option<EntryId>) -> Result<Option<EntryId>, Error> {
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    let still_waits = match after {
        Some(id) => QUEUED.get(ctx, &id)?.map(|queued| (id, queued)),
        None => None,
    };
    let (had, without_a_turn) = match still_waits {
        None => (given.had, None),
        Some((id, queued)) => match queued.turn {
            Some(turn) => (given.had.max(turn), None),
            None => (given.last, Some((queued.comes, id))),
        },
    };
    let behind = TURNS.prefix_of(&()).after(TURNS.key(&had));
    if let Some((_, id)) = TURNS.scan(ctx, behind.limit(1))?.pop() {
        return Ok(Some(id));
    }
    for clock in [BY_HEIGHT, BY_TIME] {
        let through = given.came[usize::from(clock)];
        let past = match without_a_turn {
            Some(((of, _), _)) if clock < of => continue,
            Some(((of, at), id)) if clock == of => through.max((at, id)),
            _ => through,
        };
        if let Some((_, id)) = ahead_that_came(ctx, past, clock, 1)?.pop() {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Whether a head that came still waits. Where none is `next`, the end of its run was not kept.
pub(crate) fn a_head_waits(ctx: &QueryCtx) -> Result<bool, Error> {
    let given = GIVEN.get(ctx)?.unwrap_or_default();
    let turns = TURNS.prefix_of(&()).after(TURNS.key(&given.settled));
    if !TURNS.scan(ctx, turns.limit(1))?.is_empty() {
        return Ok(true);
    }
    for clock in [BY_HEIGHT, BY_TIME] {
        let through = given.came[usize::from(clock)];
        if !ahead_that_came(ctx, through, clock, 1)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A page of what was booked before there were queues, which keep no account of it: it stands in the
/// queue of nobody. A run too old to come (`rules::sweep`) stands in none.
pub(crate) fn note_older(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    match NOTED.get(ctx)? {
        Some(Noted::All) => return Ok(None),
        Some(Noted::SinceTheWalkBegan) => {}
        None => NOTED.put(ctx, &Noted::SinceTheWalkBegan),
    }
    let note = |id, comes| match QUEUED.has(ctx, &id) {
        true => Ok(()),
        false => join(ctx, id, None, comes),
    };
    let after = after.as_deref();
    let is_by_time = after.is_some_and(|after| TIMED.owns(after));
    if is_by_time {
        let timed = TIMED.batch(ctx, after, NOTED_AT_ONCE)?;
        for ((time, id), ()) in timed.rows {
            note(id, by_time(ctx, time))?;
        }
        if timed.next.is_none() {
            NOTED.put(ctx, &Noted::All);
        }
        return Ok(timed.next);
    }
    let now = ctx.env().height;
    let oldest_to_run = START.get(ctx)?.map_or(now, |start| start.height);
    let due = DUE.batch(ctx, after, NOTED_AT_ONCE)?;
    for ((height, id), ()) in due.rows {
        let comes_yet = height >= oldest_to_run;
        if comes_yet {
            note(id, (BY_HEIGHT, height))?;
        }
    }
    let on_to_the_timed = || TIMED.prefix().as_bytes().to_vec();
    Ok(Some(due.next.unwrap_or_else(on_to_the_timed)))
}
