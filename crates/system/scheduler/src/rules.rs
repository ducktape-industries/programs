//! The rules: a program schedules only as itself, for a later block or this one's end, only the program
//! that scheduled an entry cancels it and only before it runs, only the kernel says it ran, an entry
//! whose block was missed is due until it does, and a waiting one's programs are read as they run now.
use abi::kernel::scheduler as kernel;
use abi::{Outcome, Receipt, Refusal, reason};
use awaits_role::{self as awaits, Ending, Ends as _, Unhindered};
use program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, Range, invalid, not_found, unauthorized,
    wrong_state,
};

use crate::state::{
    BY_HEIGHT, CALLED, DUE, ENTRIES, LAST_RUN, NAMES, NEXT, START, Start, TIMED, TIMES, TOLD,
};
use crate::{Entry, EntryId, Reply, RunRefused, When, in_turn, queues};

const SWEPT_AT_ONCE: u64 = 4;

pub(crate) fn entry(ctx: &QueryCtx, id: EntryId) -> Result<Option<Entry>, Error> {
    (ENTRIES.get(ctx, &id)?)
        .map(|entry| named_now(ctx, entry))
        .transpose()
}

fn named_now(ctx: &QueryCtx, entry: Entry) -> Result<Entry, Error> {
    let ran = entry.receipt.is_some();
    if ran {
        return Ok(entry);
    }
    Ok(Entry {
        scheduler: NAMES.now(ctx, &entry.scheduler)?,
        target: NAMES.now(ctx, &entry.target)?,
        ..entry
    })
}

fn kept(ctx: &QueryCtx, id: EntryId) -> Result<Entry, Error> {
    entry(ctx, id)?.ok_or_else(|| not_found(format!("no entry {id}")))
}

pub(crate) fn init(ctx: &ExecCtx) {
    let from_the_first_block = Start {
        height: 0,
        entry: 0,
        swept: 0,
    };
    START.put(ctx, &from_the_first_block);
}

// Entries kept from before applied ones were dropped go a few with each entry scheduled: an applied
// one is dropped, and one whose block was missed then, too old to run now, ends as refused.
pub(crate) fn sweep(ctx: &ExecCtx) -> Result<(), Error> {
    let from = match START.get(ctx)? {
        Some(from) => from,
        None => Start {
            height: ctx.env().height,
            entry: NEXT.get(ctx)?.unwrap_or(0),
            swept: 0,
        },
    };
    let mut range = ENTRIES.below(&from.entry);
    range.start = ENTRIES.key(&from.swept);
    let old = match from.swept < from.entry {
        true => ENTRIES.scan(ctx, range.limit(SWEPT_AT_ONCE))?,
        false => Vec::new(),
    };
    let swept = match old.last() {
        Some((id, _)) if old.len() as u64 == SWEPT_AT_ONCE => id + 1,
        _ => from.entry,
    };
    for (id, entry) in old {
        let entry = named_now(ctx, entry)?;
        let ran = entry.receipt.is_some();
        let missed = !ran && !TIMES.has(ctx, &id) && entry.height < from.height;
        match &entry.receipt {
            Some(receipt) if matches!(receipt.outcome, Outcome::Applied { .. }) => {
                ENTRIES.remove(ctx, &id)
            }
            None if missed => {
                let why = format!("entry {id} was due at {} and missed it", entry.height);
                let receipt = Receipt {
                    program: entry.target.clone(),
                    outcome: Outcome::Rejected(Refusal::new(reason::EXHAUSTED, why)),
                    events: Vec::new(),
                    nested: Vec::new(),
                };
                ended(ctx, entry, receipt)?;
            }
            _ => {}
        }
    }
    START.put(ctx, &Start { swept, ..from });
    Ok(())
}

fn unran(entry: &Entry) -> Result<(), Error> {
    let ran = entry.receipt.is_some();
    if ran {
        return Err(wrong_state(format!(
            "entry {} ran and was refused",
            entry.id
        )));
    }
    Ok(())
}

pub(crate) fn schedule(
    ctx: &ExecCtx,
    height: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let now = ctx.env().height;
    let later = height > now;
    if !later {
        return Err(invalid(format!(
            "a run is scheduled for a height after {now}, not {height}"
        )));
    }
    due_at(ctx, height, target, payload)
}

fn due_at(
    ctx: &ExecCtx,
    height: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let id = kept_new(ctx, height, target, payload)?;
    due_by(ctx, height, id, queues::of_sender(ctx))?;
    Ok(id)
}

pub(crate) fn due_by(
    ctx: &ExecCtx,
    height: u64,
    id: EntryId,
    account: Option<AccountNumber>,
) -> Result<(), Error> {
    DUE.insert(ctx, &(height, id));
    queues::join(ctx, id, account, (BY_HEIGHT, height))
}

pub(crate) fn schedule_at(
    ctx: &ExecCtx,
    time: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let next = ctx.env().height.saturating_add(1);
    let id = kept_new(ctx, next, target, payload)?;
    TIMES.put(ctx, &id, &time);
    TIMED.insert(ctx, &(time, id));
    queues::join(ctx, id, queues::of_sender(ctx), queues::by_time(ctx, time))?;
    Ok(id)
}

pub(crate) fn schedule_told(
    ctx: &ExecCtx,
    when: When,
    target: ProgramId,
    payload: Vec<u8>,
    told: Vec<u8>,
) -> Result<(), Error> {
    booked(ctx, when, target, payload, Some(told)).map(drop)
}

/// Every way to book a run in one op. One in turn is the asker's own and says nothing of its end.
pub(crate) fn book(
    ctx: &ExecCtx,
    when: When,
    target: ProgramId,
    payload: Vec<u8>,
    told: Option<Vec<u8>>,
) -> Result<(), Error> {
    let entry = booked(ctx, when, target, payload, told)?;
    ctx.set_return_data(abi::encode(&entry));
    Ok(())
}

fn booked(
    ctx: &ExecCtx,
    when: When,
    target: ProgramId,
    payload: Vec<u8>,
    told: Option<Vec<u8>>,
) -> Result<Option<EntryId>, Error> {
    let id = match when {
        When::Height(height) => schedule(ctx, height, target, payload)?,
        When::Time(time) => schedule_at(ctx, time, target, payload)?,
        When::ThisBlock => due_at(ctx, ctx.env().height, target, payload)?,
        When::InTurn => {
            in_turn::of_its_own(ctx, &target, told.is_some())?;
            in_turn::schedule(ctx, payload)?;
            Unhindered(ctx).ending(Ending::Now)?;
            return Ok(None);
        }
    };
    if let Some(told) = told {
        TOLD.put(ctx, &id, &told);
    }
    Ok(Some(id))
}

fn kept_new(
    ctx: &ExecCtx,
    height: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let scheduler = ctx.env().sending_program()?;
    sweep(ctx)?;
    let id = numbered(ctx, scheduler, height, target, payload)?;
    ctx.set_return_data(abi::encode(&id));
    let is_a_call = Unhindered(ctx).called_as().is_some();
    if is_a_call {
        CALLED.insert(ctx, &id);
    }
    Unhindered(ctx).ending(Ending::later(&id, None))?;
    Ok(id)
}

pub(crate) fn numbered(
    ctx: &ExecCtx,
    scheduler: ProgramId,
    height: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let id = NEXT.get(ctx)?.unwrap_or(0);
    let entry = Entry {
        id,
        scheduler,
        height,
        target,
        payload,
        receipt: None,
    };
    NEXT.put(ctx, &(id + 1));
    ENTRIES.put(ctx, &id, &entry);
    Ok(id)
}

fn over(ctx: &ExecCtx, id: EntryId, outcome: awaits::WorkEnd) -> Result<(), Error> {
    if !CALLED.has(ctx, &id) {
        return Ok(());
    }
    CALLED.remove(ctx, &id);
    Unhindered(ctx).end(&id, outcome)
}

fn when(ctx: &QueryCtx, entry: &Entry) -> Result<When, Error> {
    let time = TIMES.get(ctx, &entry.id)?;
    Ok(time.map_or(When::Height(entry.height), When::Time))
}

fn undue(ctx: &ExecCtx, entry: &Entry) -> Result<(), Error> {
    match TIMES.get(ctx, &entry.id)? {
        Some(time) => {
            TIMES.remove(ctx, &entry.id);
            TIMED.remove(ctx, &(time, entry.id));
        }
        None => DUE.remove(ctx, &(entry.height, entry.id)),
    }
    queues::leave(ctx, entry.id)?;
    in_turn::is_over(ctx, entry.id)
}

pub(crate) fn cancel(ctx: &ExecCtx, id: EntryId) -> Result<(), Error> {
    let canceller = ctx.env().sending_program()?;
    let entry = kept(ctx, id)?;
    let theirs = entry.scheduler == canceller;
    if !theirs {
        return Err(unauthorized(format!(
            "entry {id} is {}'s to cancel",
            entry.scheduler
        )));
    }
    unran(&entry)?;
    ENTRIES.remove(ctx, &id);
    TOLD.remove(ctx, &id);
    undue(ctx, &entry)?;
    let cancelled = format!("the run booked as entry {id} was cancelled");
    over(ctx, id, awaits::WorkEnd::withdrawn(cancelled))
}

pub(crate) fn ran(ctx: &ExecCtx, id: EntryId, receipt: Receipt) -> Result<(), Error> {
    ctx.env().kernel()?;
    let entry = kept(ctx, id)?;
    unran(&entry)?;
    let place = (when(ctx, &entry)?, id);
    LAST_RUN.put(ctx, &place);
    queues::had_its_turn(ctx, place)?;
    ended(ctx, entry, receipt)?;
    queues::has_ended(ctx)
}

/// Has `program` hear it in a run of its own as this block ends. One that spends all its fuel on what it
/// hears takes nothing back here: an entry whose end was refused would be due again, block after block.
fn tells_apart(
    ctx: &ExecCtx,
    program: ProgramId,
    heard: Vec<u8>,
    booked_by: Option<AccountNumber>,
) -> Result<(), Error> {
    let env = ctx.env();
    let id = numbered(ctx, env.program.clone(), env.height, program, heard)?;
    due_by(ctx, env.height, id, booked_by)
}

fn ended(ctx: &ExecCtx, mut entry: Entry, receipt: Receipt) -> Result<(), Error> {
    let booked_by = queues::of_entry(ctx, entry.id)?;
    undue(ctx, &entry)?;
    let told = TOLD.get(ctx, &entry.id)?;
    TOLD.remove(ctx, &entry.id);
    if let (Some(told), Outcome::Rejected(refusal)) = (told, &receipt.outcome) {
        let refused = RunRefused {
            entry: entry.id,
            refusal: refusal.clone(),
        };
        let heard = [told, abi::encode(&refused)].concat();
        tells_apart(ctx, entry.scheduler.clone(), heard, booked_by)?;
    }
    let of = format!("the run of {} booked as entry {}", entry.target, entry.id);
    let came = match &receipt.outcome {
        Outcome::Applied { .. } => awaits::WorkEnd::done(format!("{of} went through")),
        Outcome::Rejected(refusal) => {
            awaits::WorkEnd::failed(format!("{of} was refused: {}", refusal.sentence))
        }
    };
    over(ctx, entry.id, came)?;
    let applied = matches!(receipt.outcome, Outcome::Applied { .. });
    if applied {
        ENTRIES.remove(ctx, &entry.id);
        return Ok(());
    }
    entry.receipt = Some(receipt);
    ENTRIES.put(ctx, &entry.id, &entry);
    Ok(())
}

pub(crate) fn due(
    ctx: &QueryCtx,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> Result<Reply, Error> {
    let mut range = DUE.prefix_of(&height);
    if let Some(after) = after {
        range = range.after(DUE.key(&(height, after)));
    }
    range.limit = limit.map(u64::from);
    let mut entries = Vec::new();
    for (_, id) in DUE.scan(ctx, range)? {
        entries.push(kept(ctx, id)?);
    }
    let asked_of_this_block = height == ctx.env().height;
    if asked_of_this_block {
        let come = whose_time_came(ctx, None, u64::MAX)?;
        let past_the_cursor = |entry: &Entry| after.is_none_or(|after| entry.id > after);
        entries.extend(come.into_iter().filter(past_the_cursor));
        entries.sort_by_key(|entry| entry.id);
        entries.truncate(limit.map_or(usize::MAX, |limit| limit as usize));
    }
    let full = limit.is_some_and(|limit| entries.len() == limit as usize);
    let next = match full {
        true => entries.last().map(|entry| entry.id),
        false => None,
    };
    Ok(Reply::Due { entries, next })
}

// What the kernel has to run as a block ends. It asks for one entry at a time where the block may have
// no room for all of them, and is answered whose turn it is. A page runs whole in its block.
pub(crate) fn owed(
    ctx: &QueryCtx,
    height: u64,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> Result<kernel::Reply, Error> {
    let one_at_a_time = limit == Some(1);
    let limit = limit.map_or(store::LISTED, u64::from);
    let entries = match one_at_a_time && queues::are_whole(ctx)? {
        true => whose_turn(ctx, height, after)?.into_iter().collect(),
        false => {
            let past = after.map(|after| past(ctx, after)).transpose()?.flatten();
            oldest_first(ctx, height, past, limit)?
        }
    };
    let next = match entries.len() as u64 == limit {
        true => entries.last().map(|entry| entry.id),
        false => None,
    };
    Ok(kernel::Reply::Due { entries, next })
}

// The oldest of an account's runs stands for all of them. Where only runs are left whose end could not
// be kept, they and what stands behind them come last, the oldest first. All that came is answered at
// the block's own height: a kernel that goes on where an earlier block ended walks up to it from there,
// and would run what waits still at each height between.
fn whose_turn(ctx: &QueryCtx, height: u64, after: Option<EntryId>) -> Result<Option<Entry>, Error> {
    let walks_up = after.is_none() && height < ctx.env().height;
    if walks_up {
        return Ok(None);
    }
    let mut came_last = match after {
        Some(id) if queues::comes_last(ctx, id)? => past(ctx, id)?,
        _ => None,
    };
    if came_last.is_none() {
        if let Some(id) = queues::next(ctx, after)? {
            return kept(ctx, id).map(Some);
        }
        if !queues::a_head_waits(ctx)? {
            return Ok(None);
        }
        came_last = queues::came_last(ctx)?;
    }
    loop {
        let page = oldest_first(ctx, height, came_last, store::LISTED)?;
        let Some(last) = page.last() else {
            return Ok(None);
        };
        came_last = Some((when(ctx, last)?, last.id));
        for entry in page {
            if queues::comes_last(ctx, entry.id)? {
                return Ok(Some(entry));
            }
        }
    }
}

// The entries due by a height, the ones an earlier block could not run first, and then the ones whose
// time came.
fn oldest_first(
    ctx: &QueryCtx,
    height: u64,
    past: Option<(When, EntryId)>,
    limit: u64,
) -> Result<Vec<Entry>, Error> {
    let mut entries = Vec::new();
    let mut past_time = None;
    if let Some((When::Time(time), id)) = past {
        past_time = Some((time, id));
    } else {
        let from = START.get(ctx)?.map_or(height, |from| from.height);
        let mut range = DUE.prefix_of(&height);
        range.start = DUE.prefix_of(&from.min(height)).start;
        if let Some((When::Height(due), id)) = past {
            let past = DUE.key(&(due, id));
            if past >= range.start {
                range = range.after(past);
            }
        }
        for (_, id) in DUE.scan(ctx, range.limit(limit))? {
            entries.push(kept(ctx, id)?);
        }
    }
    let asked_of_this_block = height == ctx.env().height;
    if asked_of_this_block {
        let room = limit - entries.len() as u64;
        entries.extend(whose_time_came(ctx, past_time, room)?);
    }
    Ok(entries)
}

// Goes on after an entry only while that one is still booked: a page after one that ran or was
// cancelled starts over, so it may say an entry again and never leaves one out.
pub(crate) fn waiting(
    ctx: &QueryCtx,
    after: Option<EntryId>,
    limit: Option<u32>,
) -> Result<Reply, Error> {
    let limit = limit.map_or(store::LISTED, u64::from);
    let entry = match after {
        Some(id) => ENTRIES.get(ctx, &id)?,
        None => None,
    };
    let from = match entry.filter(|entry| entry.receipt.is_none()) {
        Some(booked) => Some((when(ctx, &booked)?, booked.id)),
        None => None,
    };
    let mut due = DUE.prefix_of(&());
    let mut timed = TIMED.prefix_of(&());
    let mut ids = Vec::new();
    if let Some((When::Time(time), id)) = from {
        timed = timed.after(TIMED.key(&(time, id)));
    } else {
        if let Some((When::Height(height), id)) = from {
            due = due.after(DUE.key(&(height, id)));
        }
        ids = DUE.scan(ctx, due.limit(limit))?;
    }
    let room = limit.saturating_sub(ids.len() as u64);
    if room > 0 {
        ids.extend(TIMED.scan(ctx, timed.limit(room))?);
    }
    let mut entries = Vec::new();
    for (_, id) in ids {
        entries.push(kept(ctx, id)?);
    }
    let next = match entries.len() as u64 >= limit {
        true => entries.last().map(|entry| entry.id),
        false => None,
    };
    Ok(Reply::Due { entries, next })
}

// Where a page goes on after entry `id`: past the last run when that was it, or when it is gone,
// since what the kernel listed before it asks again has run or was cancelled by a run.
fn past(ctx: &QueryCtx, id: EntryId) -> Result<Option<(When, EntryId)>, Error> {
    let last_run = LAST_RUN.get(ctx)?;
    let ran_last = last_run.is_some_and(|(_, last)| last == id);
    match ENTRIES.get(ctx, &id)? {
        Some(entry) if !ran_last => Ok(Some((when(ctx, &entry)?, id))),
        _ => Ok(last_run),
    }
}

// An entry booked in this very block has to wait for a later one, however old its time.
fn whose_time_came(
    ctx: &QueryCtx,
    past: Option<(u64, EntryId)>,
    room: u64,
) -> Result<Vec<Entry>, Error> {
    let env = ctx.env();
    let end = [TIMED.key(&(env.time, EntryId::MAX)), vec![0]].concat();
    let mut start = TIMED.prefix_of(&()).start;
    if let Some(past) = past {
        start = [TIMED.key(&past), vec![0]].concat();
    }
    let mut entries = Vec::new();
    let page = room.min(store::LISTED);
    while (entries.len() as u64) < room {
        let reached = Range::new(start, Some(end.clone())).limit(page);
        let come = TIMED.scan(ctx, reached)?;
        let Some(last) = come.last() else {
            break;
        };
        start = [TIMED.key(last), vec![0]].concat();
        for (_, id) in &come {
            entries.push(kept(ctx, *id)?);
        }
        entries.retain(|entry| entry.height <= env.height);
        if (come.len() as u64) < page {
            break;
        }
    }
    entries.truncate(usize::try_from(room).unwrap_or(usize::MAX));
    Ok(entries)
}
