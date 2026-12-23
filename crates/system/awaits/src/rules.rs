//! The rules: a ticket opens when the kernel parks a frame on a call, and closes when the called
//! program resolves it or when its frame finishes.

use awaits_contract::{Answer, Call, FrameId, Op, Ticket, TicketRow};
use program::kernel::{error_from, refusal_from};
use program::{Error, ExecCtx, ProgramId, QueryCtx, Range, unauthorized, wrong_state};
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;
use std::collections::BTreeSet;
use store::{LISTED, Map, Set};

pub(crate) const TICKETS: Map<Ticket, TicketRow> = Map::new("t/");
pub(crate) const BY_FRAME: Set<(FrameId, Ticket)> = Set::new("f/");
pub(crate) const OWED: Set<(ProgramId, Ticket)> = Set::new("o/");
pub(crate) const UNOPENED: Map<ProgramId, (u64, Vec<Ticket>)> = Map::new("unopened/");

fn open(ctx: &ExecCtx, row: &TicketRow) {
    TICKETS.put(ctx, &row.ticket, row);
    BY_FRAME.insert(ctx, &(row.frame, row.ticket));
    OWED.insert(ctx, &(row.target.clone(), row.ticket));
}

fn shut(ctx: &ExecCtx, row: &TicketRow) {
    TICKETS.remove(ctx, &row.ticket);
    BY_FRAME.remove(ctx, &(row.frame, row.ticket));
    OWED.remove(ctx, &(row.target.clone(), row.ticket));
}

fn hand(ctx: &ExecCtx, row: TicketRow, answer: Answer) -> Result<(), Error> {
    shut(ctx, &row);
    ctx.resume(row.frame, row.ticket, answer.map_err(error_from))
}

pub(crate) fn park(
    ctx: &ExecCtx,
    frame: FrameId,
    program: ProgramId,
    calls: Vec<Call>,
) -> Result<(), Error> {
    ctx.env().kernel()?;
    let opened = ctx.env().height;
    for call in calls {
        let answered = answered_unopened(ctx, &call.target)?;
        if answered.contains(&call.ticket) {
            return Err(wrong_state(format!(
                "{} answered call {} before its caller waited for it: it returns that answer rather than deferring it",
                call.target, call.ticket
            )));
        }
        let row = TicketRow {
            ticket: call.ticket,
            frame,
            caller: program.clone(),
            target: call.target,
            opened,
        };
        open(ctx, &row);
    }
    let mut waiting = BY_FRAME.prefix_of(&frame);
    waiting.limit = Some(1);
    let waits = !BY_FRAME.scan(ctx, waiting)?.is_empty();
    match waits {
        true => Ok(()),
        false => Err(wrong_state(format!("frame {frame} awaits nothing"))),
    }
}

pub(crate) fn resolve(ctx: &ExecCtx, ticket: Ticket, answer: Answer) -> Result<(), Error> {
    let Some(row) = TICKETS.get(ctx, &ticket)? else {
        return match ctx.env().sending_program() {
            Ok(program) => remember_unopened(ctx, program, ticket),
            Err(_) => Ok(()),
        };
    };
    let by_target = ctx.sent_by(&row.target).is_ok();
    if !by_target {
        return Err(unauthorized(format!(
            "only {} answers call {ticket}",
            row.target
        )));
    }
    hand(ctx, row, answer)
}

fn remember_unopened(ctx: &ExecCtx, program: ProgramId, ticket: Ticket) -> Result<(), Error> {
    let mut answered = answered_unopened(ctx, &program)?;
    answered.push(ticket);
    UNOPENED.put(ctx, &program, &(ctx.env().height, answered));
    Ok(())
}

fn answered_unopened(ctx: &QueryCtx, program: &ProgramId) -> Result<Vec<Ticket>, Error> {
    let this_block = ctx.env().height;
    Ok(match UNOPENED.get(ctx, program)? {
        Some((height, answered)) if height == this_block => answered,
        _ => Vec::new(),
    })
}

pub(crate) fn stopped(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    if runs(ctx, &program)? {
        return Err(wrong_state(format!(
            "{program} runs: it answers the calls it owes itself"
        )));
    }
    let mut range = OWED.prefix_of(&program);
    range.limit = Some(LISTED + 1);
    let owed = OWED.scan(ctx, range)?;
    let mut more = owed.len() as u64 > LISTED;
    let mut resumed = BTreeSet::new();
    for (_, ticket) in owed.into_iter().take(LISTED as usize) {
        let Some(row) = TICKETS.get(ctx, &ticket)? else {
            continue;
        };
        let first_of_its_frame = resumed.insert(row.frame);
        if !first_of_its_frame {
            more = true;
            continue;
        }
        let refusal = wrong_state(format!("{program} stopped while it owed this answer"));
        hand(ctx, row, Err(refusal_from(refusal)))?;
    }
    match more {
        true => refuse_the_rest(ctx, program),
        false => Ok(()),
    }
}

fn refuse_the_rest(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let next = scheduler_contract::Op::Schedule {
        height: ctx.env().height.saturating_add(1),
        target: ctx.env().program.clone(),
        payload: abi::encode(&Op::Stopped { program }),
    };
    ctx.emit(scheduler, &next, program::Reply::None);
    Ok(())
}

fn runs(ctx: &QueryCtx, program: &ProgramId) -> Result<bool, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Program(program.clone());
    match ctx.query(programs, &asked)? {
        programs_contract::Reply::Program { entry, .. } => Ok(entry.is_some()),
        _ => Err(wrong_state(
            "the programs role answered Program with another reply",
        )),
    }
}

pub(crate) fn close(ctx: &ExecCtx, frame: FrameId) -> Result<(), Error> {
    ctx.env().kernel()?;
    for (_, ticket) in BY_FRAME.scan(ctx, BY_FRAME.prefix_of(&frame))? {
        if let Some(row) = TICKETS.get(ctx, &ticket)? {
            shut(ctx, &row);
        }
    }
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<Ticket>,
    last: Option<Ticket>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    follow(ctx, &Renames::of(from, to), None, None)
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<Ticket>,
    last: Option<Ticket>,
) -> Result<(), Error> {
    let mut range = TICKETS.prefix_of(&());
    if let Some(first) = first {
        range.start = TICKETS.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([TICKETS.key(&last), vec![0]].concat());
    }
    for (_, row) in TICKETS.scan(ctx, range)? {
        let moved = TicketRow {
            caller: renamed.id(&row.caller),
            target: renamed.id(&row.target),
            ..row.clone()
        };
        if moved != row {
            shut(ctx, &row);
            open(ctx, &moved);
        }
    }
    Ok(())
}

pub(crate) fn ticket(ctx: &QueryCtx, ticket: Ticket) -> Result<Option<TicketRow>, Error> {
    TICKETS.get(ctx, &ticket)
}

fn rows(
    ctx: &QueryCtx,
    tickets: impl IntoIterator<Item = Ticket>,
) -> Result<Vec<TicketRow>, Error> {
    let mut rows = Vec::new();
    for ticket in tickets {
        if let Some(row) = TICKETS.get(ctx, &ticket)? {
            rows.push(row);
        }
    }
    Ok(rows)
}

pub(crate) fn owed(
    ctx: &QueryCtx,
    target: ProgramId,
    after: Option<Ticket>,
    limit: u32,
) -> Result<Vec<TicketRow>, Error> {
    let mut range: Range = OWED.prefix_of(&target);
    if let Some(after) = after {
        range = range.after(OWED.key(&(target.clone(), after)));
    }
    range.limit = Some(u64::from(limit));
    let tickets = OWED.scan(ctx, range)?.into_iter().map(|(_, ticket)| ticket);
    rows(ctx, tickets)
}
