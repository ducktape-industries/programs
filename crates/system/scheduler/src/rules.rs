//! The rules: a program schedules only as itself and only for a later block, only the program
//! that scheduled an entry cancels it and only before it runs, and only the kernel says it ran. A run
//! refused is told to the program that asked to hear, whose own refusal to hear it changes nothing.
use abi::{Outcome, Receipt};
use program::{
    Error, ExecCtx, ProgramId, QueryCtx, Reply as Wanted, invalid, not_found, unauthorized,
    wrong_state,
};
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;

use crate::state::{DUE, ENTRIES, NAMING, NEXT, TIMED, TIMES, TOLD};
use crate::{Entry, EntryId, Reply, RunRefused, When};

fn kept(ctx: &QueryCtx, id: EntryId) -> Result<Entry, Error> {
    ENTRIES
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no entry {id}")))
}

fn names(entry: &Entry) -> Vec<ProgramId> {
    match entry.receipt {
        Some(_) => Vec::new(),
        None => vec![entry.scheduler.clone(), entry.target.clone()],
    }
}

fn noted(ctx: &ExecCtx, entry: &Entry) {
    for program in names(entry) {
        NAMING.note(ctx, &program, &entry.id);
    }
}

fn forgotten(ctx: &ExecCtx, entry: &Entry) {
    for program in [&entry.scheduler, &entry.target] {
        NAMING.forget(ctx, program, &entry.id);
    }
}

pub(crate) fn init(ctx: &ExecCtx) -> Result<(), Error> {
    NAMING.walk(ctx, &ENTRIES, u64::MAX, |_, entry| Ok(names(entry)))?;
    Ok(())
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let done = NAMING.walk(ctx, &ENTRIES, limit, |_, entry| Ok(names(entry)))?;
    ctx.set_return_data(abi::encode(&done));
    Ok(())
}

fn unran(entry: &Entry) -> Result<(), Error> {
    let ran = entry.receipt.is_some();
    if ran {
        return Err(wrong_state(format!("entry {} ran", entry.id)));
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
    let id = kept_new(ctx, height, target, payload)?;
    DUE.insert(ctx, &(height, id));
    Ok(id)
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
    Ok(id)
}

pub(crate) fn schedule_told(
    ctx: &ExecCtx,
    when: When,
    target: ProgramId,
    payload: Vec<u8>,
    told: Vec<u8>,
) -> Result<(), Error> {
    let id = match when {
        When::Height(height) => schedule(ctx, height, target, payload)?,
        When::Time(time) => schedule_at(ctx, time, target, payload)?,
    };
    TOLD.put(ctx, &id, &told);
    Ok(())
}

fn kept_new(
    ctx: &ExecCtx,
    height: u64,
    target: ProgramId,
    payload: Vec<u8>,
) -> Result<EntryId, Error> {
    let scheduler = ctx.env().sending_program()?;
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
    noted(ctx, &entry);
    ENTRIES.put(ctx, &id, &entry);
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

fn undue(ctx: &ExecCtx, entry: &Entry) -> Result<(), Error> {
    match TIMES.get(ctx, &entry.id)? {
        Some(time) => {
            TIMES.remove(ctx, &entry.id);
            TIMED.remove(ctx, &(time, entry.id));
        }
        None => DUE.remove(ctx, &(entry.height, entry.id)),
    }
    Ok(())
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
    forgotten(ctx, &entry);
    ENTRIES.remove(ctx, &id);
    TOLD.remove(ctx, &id);
    undue(ctx, &entry)?;
    Ok(())
}

pub(crate) fn ran(ctx: &ExecCtx, id: EntryId, receipt: Receipt) -> Result<(), Error> {
    ctx.env().kernel()?;
    let mut entry = kept(ctx, id)?;
    unran(&entry)?;
    undue(ctx, &entry)?;
    forgotten(ctx, &entry);
    let told = TOLD.get(ctx, &id)?;
    TOLD.remove(ctx, &id);
    if let (Some(told), Outcome::Rejected(refusal)) = (told, &receipt.outcome) {
        let refused = RunRefused {
            entry: id,
            refusal: refusal.clone(),
        };
        let heard = [told, abi::encode(&refused)].concat();
        ctx.emit_raw(entry.scheduler.clone(), heard, Wanted::Wanted);
    }
    entry.receipt = Some(receipt);
    ENTRIES.put(ctx, &id, &entry);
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
        entries.extend(whose_time_came(ctx, height, after)?);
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

fn whose_time_came(
    ctx: &QueryCtx,
    height: u64,
    after: Option<EntryId>,
) -> Result<Vec<Entry>, Error> {
    let mut reached = TIMED.prefix_of(&());
    reached.end = Some([TIMED.key(&(ctx.env().time, EntryId::MAX)), vec![0]].concat());
    let mut entries = Vec::new();
    for (_, id) in TIMED.scan(ctx, reached)? {
        let entry = kept(ctx, id)?;
        let past_the_cursor = after.is_none_or(|after| id > after);
        let may_run = entry.height <= height;
        if past_the_cursor & may_run {
            entries.push(entry);
        }
    }
    Ok(entries)
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<(u64, EntryId)>,
    last: Option<(u64, EntryId)>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let renamed = Renames::of(from, to);
    for id in NAMING.naming(ctx, from)? {
        followed(ctx, &renamed, id)?;
    }
    Ok(())
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<(u64, EntryId)>,
    last: Option<(u64, EntryId)>,
) -> Result<(), Error> {
    let mut range = DUE.prefix_of(&());
    if let Some(first) = first {
        range.start = DUE.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([DUE.key(&last), vec![0]].concat());
    }
    for (_, id) in DUE.scan(ctx, range)? {
        followed(ctx, renamed, id)?;
    }
    for (_, id) in TIMED.scan(ctx, TIMED.prefix_of(&()))? {
        followed(ctx, renamed, id)?;
    }
    Ok(())
}

fn followed(ctx: &ExecCtx, renamed: &Renames, id: EntryId) -> Result<(), Error> {
    let Some(entry) = ENTRIES.get(ctx, &id)? else {
        return Ok(());
    };
    if entry.receipt.is_some() {
        forgotten(ctx, &entry);
        return Ok(());
    }
    let moved = Entry {
        scheduler: renamed.id(&entry.scheduler),
        target: renamed.id(&entry.target),
        ..entry.clone()
    };
    if moved != entry {
        forgotten(ctx, &entry);
        noted(ctx, &moved);
        ENTRIES.put(ctx, &id, &moved);
    }
    Ok(())
}

pub(crate) fn entry(ctx: &QueryCtx, id: EntryId) -> Result<Option<Entry>, Error> {
    ENTRIES.get(ctx, &id)
}
