//! The calls whose end somebody asked for: a hold made before its call runs waits a block for the
//! call to stay open, and what comes of an open one is brought to each holder in a run of its own.
use abi::Refusal;
use awaits_contract::{
    Answer, Awaited, AwaitedCall, BringTo, CallBrought, CallCame, EndId, EndsLater, GoesOnAs,
    HeldCall, Holder, Op, OpenCall, Ticket, TicketRow, WorkEnd,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, MessageId, ProgramId, QueryCtx, Reply};
use store::{Item, LISTED, Map, Set};

use crate::rules::{NAMES, never_answered, runs};

/// A hold on a call that has not stayed open yet: its number, who asked and where its end goes.
type Asked = (Ticket, ProgramId, BringTo);

/// What came of the calls one end closes; `heard` is the program whose own run already took it.
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Ended {
    came: CallCame,
    heard: Option<ProgramId>,
}

pub(crate) const FRESH: Map<ProgramId, (u64, Vec<Asked>)> = Map::new("fresh/");
pub(crate) const HELD: Map<Ticket, HeldCall> = Map::new("held/");
pub(crate) const HELD_FROM: Set<(ProgramId, Ticket)> = Set::new("held-from/");
pub(crate) const CALLER_GONE: Set<(ProgramId, Ticket)> = Set::new("caller-gone/");
pub(crate) const HOLDERS: Map<(Ticket, u32), Holder> = Map::new("holder/");
pub(crate) const WORK: Map<(ProgramId, Vec<u8>), EndId> = Map::new("work/");
pub(crate) const ENDS: Set<(EndId, Ticket)> = Set::new("ends/");
pub(crate) const ENDED: Map<EndId, Ended> = Map::new("ended/");
pub(crate) const BRINGING: Map<u64, (EndId, Ticket, u32)> = Map::new("bringing/");
pub(crate) const NEXT: Item<EndId> = Item::new("next-end");

pub(crate) fn hold(ctx: &ExecCtx, call: AwaitedCall, to: BringTo) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let held = held(ctx, call.ticket)?.filter(|held| held.target == call.program);
    if held.is_some() {
        return add_holder(ctx, call.ticket, by, to);
    }
    let open = crate::rules::ticket(ctx, call.ticket)?;
    if let Some(row) = open.filter(|row| row.target == call.program) {
        let held = open_held(ctx, &row.caller, &row.target, row.ticket)?;
        HELD.put(
            ctx,
            &row.ticket,
            &HeldCall {
                parked: true,
                ..held
            },
        );
        return add_holder(ctx, call.ticket, by, to);
    }
    let mut asked = fresh(ctx, &call.program)?;
    asked.push((call.ticket, by, to));
    keep_fresh(ctx, &call.program, asked)
}

fn fresh(ctx: &QueryCtx, called: &ProgramId) -> Result<Vec<Asked>, Error> {
    let this_block = ctx.env().height;
    let called = NAMES.stored(ctx, called)?;
    Ok(match FRESH.get(ctx, &called)? {
        Some((height, asked)) if height == this_block => asked,
        _ => Vec::new(),
    })
}

fn keep_fresh(ctx: &ExecCtx, called: &ProgramId, asked: Vec<Asked>) -> Result<(), Error> {
    let called = NAMES.stored(ctx, called)?;
    FRESH.put(ctx, &called, &(ctx.env().height, asked));
    Ok(())
}

fn stays_open(
    ctx: &ExecCtx,
    target: &ProgramId,
    ticket: Ticket,
) -> Result<Option<HeldCall>, Error> {
    if let Some(held) = held(ctx, ticket)? {
        return Ok(Some(held));
    }
    let of_this_call = |asked: &Asked| asked.0 == ticket;
    let (asked, others): (Vec<_>, Vec<_>) = fresh(ctx, target)?.into_iter().partition(of_this_call);
    let Some((_, caller, _)) = asked.first() else {
        return Ok(None);
    };
    let held = open_held(ctx, caller, target, ticket)?;
    keep_fresh(ctx, target, others)?;
    for (_, by, to) in asked {
        add_holder(ctx, ticket, by, to)?;
    }
    Ok(Some(held))
}

fn open_held(
    ctx: &ExecCtx,
    caller: &ProgramId,
    target: &ProgramId,
    ticket: Ticket,
) -> Result<HeldCall, Error> {
    let held = HeldCall {
        ticket,
        caller: caller.clone(),
        target: target.clone(),
        opened: ctx.env().height,
        parked: false,
        later: None,
    };
    HELD.put(ctx, &ticket, &held);
    HELD_FROM.insert(ctx, &(NAMES.stored(ctx, target)?, ticket));
    Ok(held)
}

fn add_holder(ctx: &ExecCtx, ticket: Ticket, by: ProgramId, to: BringTo) -> Result<(), Error> {
    let mut newest = HOLDERS.prefix_of(&ticket);
    newest.order = program::Order::Descending;
    newest.limit = Some(1);
    let last = HOLDERS.scan(ctx, newest)?.pop();
    let number = last.map_or(0, |((_, number), _)| number + 1);
    let holder = Holder {
        number,
        by,
        to,
        refused: None,
    };
    HOLDERS.put(ctx, &(ticket, number), &holder);
    Ok(())
}

pub(crate) fn parked(ctx: &ExecCtx, row: &TicketRow) -> Result<(), Error> {
    if let Some(held) = stays_open(ctx, &row.target, row.ticket)? {
        let waiting = HeldCall {
            caller: row.caller.clone(),
            parked: true,
            ..held
        };
        HELD.put(ctx, &row.ticket, &waiting);
    }
    Ok(())
}

pub(crate) fn caller_gone(ctx: &ExecCtx, row: &TicketRow) -> Result<(), Error> {
    let only_its_answer_ends_it = held(ctx, row.ticket)?.is_some_and(|held| held.later.is_none());
    if only_its_answer_ends_it {
        CALLER_GONE.insert(ctx, &(NAMES.stored(ctx, &row.target)?, row.ticket));
    }
    Ok(())
}

pub(crate) fn later(
    ctx: &ExecCtx,
    ticket: Ticket,
    work: Vec<u8>,
    about: Option<String>,
) -> Result<(), Error> {
    let target = ctx.env().sending_program()?;
    let Some(held) = stays_open(ctx, &target, ticket)? else {
        return Ok(());
    };
    let said_already = held.later.is_some();
    let by_another = held.target != target;
    if said_already || by_another {
        return Ok(());
    }
    let named = (NAMES.stored(ctx, &target)?, work);
    CALLER_GONE.remove(ctx, &(named.0.clone(), ticket));
    let end = match WORK.get(ctx, &named)? {
        Some(end) => end,
        None => {
            let end = next_end(ctx)?;
            WORK.put(ctx, &named, &end);
            end
        }
    };
    ENDS.insert(ctx, &(end, ticket));
    let (_, work) = named;
    let later = Some(EndsLater { end, work, about });
    HELD.put(ctx, &ticket, &HeldCall { later, ..held });
    Ok(())
}

fn next_end(ctx: &ExecCtx) -> Result<EndId, Error> {
    let end = NEXT.get(ctx)?.unwrap_or_default();
    NEXT.put(ctx, &(end + 1));
    Ok(end)
}

pub(crate) fn end(ctx: &ExecCtx, work: Vec<u8>, outcome: WorkEnd) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    end_work(ctx, &by, work, outcome)
}

fn end_work(ctx: &ExecCtx, by: &ProgramId, work: Vec<u8>, outcome: WorkEnd) -> Result<(), Error> {
    let named = (NAMES.stored(ctx, by)?, work);
    let Some(end) = WORK.get(ctx, &named)? else {
        return Ok(());
    };
    WORK.remove(ctx, &named);
    let ended = Ended {
        came: CallCame::End(outcome),
        heard: None,
    };
    ENDED.put(ctx, &end, &ended);
    book(ctx, end, None)
}

fn book(ctx: &ExecCtx, end: EndId, after: Option<(Ticket, u32)>) -> Result<(), Error> {
    scheduler_role::again_next_block(ctx, &Op::Bring { end, after })
}

pub(crate) fn answered(ctx: &ExecCtx, row: &TicketRow, answer: &Answer) -> Result<(), Error> {
    let Some(held) = held(ctx, row.ticket)? else {
        return Ok(());
    };
    if !is_its_end(&held, answer) {
        return Ok(());
    }
    let mut first = HOLDERS.prefix_of(&row.ticket);
    first.limit = Some(2);
    let holders = HOLDERS.scan(ctx, first)?;
    let nobody_else = matches!(holders.as_slice(), [(_, only)] if only.by == row.caller);
    if nobody_else {
        for (key, _) in &holders {
            HOLDERS.remove(ctx, key);
        }
        return let_go(ctx, &held);
    }
    bring_answer(ctx, held, answer.clone(), Some(row.caller.clone()))
}

fn is_its_end(held: &HeldCall, answer: &Answer) -> bool {
    answer.is_err() || held.later.is_none()
}

pub(crate) fn answered_after_its_run(
    ctx: &ExecCtx,
    target: &ProgramId,
    ticket: Ticket,
    answer: Answer,
) -> Result<bool, Error> {
    let gone = held(ctx, ticket)?.filter(|held| held.parked && held.target == *target);
    match gone {
        Some(held) => bring_answer(ctx, held, answer, None).map(|()| true),
        None => Ok(false),
    }
}

fn bring_answer(
    ctx: &ExecCtx,
    mut held: HeldCall,
    answer: Answer,
    heard: Option<ProgramId>,
) -> Result<(), Error> {
    if is_its_end(&held, &answer) {
        leave_its_work(ctx, &held)?;
        held.later = None;
    }
    CALLER_GONE.remove(ctx, &(NAMES.stored(ctx, &held.target)?, held.ticket));
    held.parked = false;
    HELD.put(ctx, &held.ticket, &held);
    let end = next_end(ctx)?;
    let came = CallCame::Answer(answer);
    ENDED.put(ctx, &end, &Ended { came, heard });
    ENDS.insert(ctx, &(end, held.ticket));
    book(ctx, end, None)
}

fn leave_its_work(ctx: &ExecCtx, held: &HeldCall) -> Result<(), Error> {
    let Some(later) = &held.later else {
        return Ok(());
    };
    ENDS.remove(ctx, &(later.end, held.ticket));
    let mut others = ENDS.prefix_of(&later.end);
    others.limit = Some(1);
    let nobody_waits = ENDS.scan(ctx, others)?.is_empty();
    let named = (NAMES.stored(ctx, &held.target)?, later.work.clone());
    let named_for_nobody = nobody_waits && WORK.get(ctx, &named)? == Some(later.end);
    if named_for_nobody {
        WORK.remove(ctx, &named);
    }
    Ok(())
}

fn let_go(ctx: &ExecCtx, held: &HeldCall) -> Result<(), Error> {
    leave_its_work(ctx, held)?;
    HELD.remove(ctx, &held.ticket);
    HELD_FROM.remove(ctx, &(NAMES.stored(ctx, &held.target)?, held.ticket));
    Ok(())
}

pub(crate) fn bring(ctx: &ExecCtx, end: EndId, after: Option<(Ticket, u32)>) -> Result<(), Error> {
    let Some(ended) = ENDED.get(ctx, &end)? else {
        return Ok(());
    };
    let Some((held, holder)) = next_holder(ctx, end, after)? else {
        return Ok(());
    };
    let here = (held.ticket, holder.number);
    if next_holder(ctx, end, Some(here))?.is_some() {
        book(ctx, end, Some(here))?;
    }
    let took_it_itself = ended.heard.as_ref() == Some(&holder.by);
    let goes_on = matches!(&ended.came, CallCame::Answer(answer) if !is_its_end(&held, answer));
    let not_its_answer = goes_on && holder.by != held.caller;
    if took_it_itself || not_its_answer {
        return brought(ctx, end, here);
    }
    let call = AwaitedCall {
        program: held.target.clone(),
        ticket: held.ticket,
    };
    match (holder.to, ended.came) {
        (BringTo::Me(mut op), came) => {
            op.extend(abi::encode(&CallBrought { call, came }));
            let message = ctx.emit_raw(holder.by, op, Reply::Wanted);
            BRINGING.put(ctx, &message.seq, &(end, held.ticket, holder.number));
            Ok(())
        }
        (BringTo::Work(_), CallCame::Answer(_)) if goes_on => brought(ctx, end, here),
        (BringTo::Work(work), CallCame::Answer(answer)) => {
            let outcome = WorkEnd::of_answer(&call.program, answer);
            end_work(ctx, &holder.by, work, outcome)?;
            brought(ctx, end, here)
        }
        (BringTo::Work(work), CallCame::End(outcome)) => {
            end_work(ctx, &holder.by, work, outcome)?;
            brought(ctx, end, here)
        }
    }
}

fn next_holder(
    ctx: &QueryCtx,
    end: EndId,
    after: Option<(Ticket, u32)>,
) -> Result<Option<(HeldCall, Holder)>, Error> {
    let mut from = after;
    loop {
        if let Some((ticket, number)) = from {
            let mut others = HOLDERS
                .prefix_of(&ticket)
                .after(HOLDERS.key(&(ticket, number)));
            others.limit = Some(1);
            let still_held = held(ctx, ticket)?;
            let next = HOLDERS.scan(ctx, others)?.pop();
            if let (Some(held), Some((_, holder))) = (still_held, next) {
                return Ok(Some((held, now(ctx, holder)?)));
            }
        }
        let mut tickets = ENDS.prefix_of(&end);
        if let Some((ticket, _)) = from {
            tickets = tickets.after(ENDS.key(&(end, ticket)));
        }
        tickets.limit = Some(1);
        let Some((_, ticket)) = ENDS.scan(ctx, tickets)?.pop() else {
            return Ok(None);
        };
        let mut first = HOLDERS.prefix_of(&ticket);
        first.limit = Some(1);
        let first = HOLDERS.scan(ctx, first)?.pop();
        if let (Some(held), Some((_, holder))) = (held(ctx, ticket)?, first) {
            return Ok(Some((held, now(ctx, holder)?)));
        }
        from = Some((ticket, u32::MAX));
    }
}

fn brought(ctx: &ExecCtx, end: EndId, (ticket, number): (Ticket, u32)) -> Result<(), Error> {
    let (Some(ended), Some(held)) = (ENDED.get(ctx, &end)?, held(ctx, ticket)?) else {
        return Ok(());
    };
    let goes_on = matches!(&ended.came, CallCame::Answer(answer) if !is_its_end(&held, answer));
    if goes_on {
        let mut others = HOLDERS
            .prefix_of(&ticket)
            .after(HOLDERS.key(&(ticket, number)));
        others.limit = Some(1);
        if HOLDERS.scan(ctx, others)?.is_empty() {
            ENDS.remove(ctx, &(end, ticket));
        }
    } else {
        HOLDERS.remove(ctx, &(ticket, number));
        let mut others = HOLDERS.prefix_of(&ticket);
        others.limit = Some(1);
        if HOLDERS.scan(ctx, others)?.is_empty() {
            ENDS.remove(ctx, &(end, ticket));
            let_go(ctx, &held)?;
        }
    }
    let mut calls = ENDS.prefix_of(&end);
    calls.limit = Some(1);
    if ENDS.scan(ctx, calls)?.is_empty() {
        ENDED.remove(ctx, &end);
    }
    Ok(())
}

pub(crate) fn took(
    ctx: &ExecCtx,
    message: &MessageId,
    refused: Option<&Refusal>,
) -> Result<(), Error> {
    let Some((end, ticket, number)) = BRINGING.get(ctx, &message.seq)? else {
        return Ok(());
    };
    BRINGING.remove(ctx, &message.seq);
    let Some(refusal) = refused else {
        return brought(ctx, end, (ticket, number));
    };
    let Some(holder) = HOLDERS.get(ctx, &(ticket, number))? else {
        return Ok(());
    };
    let by = NAMES.now(ctx, &holder.by)?;
    if !runs(ctx, &by)? {
        return brought(ctx, end, (ticket, number));
    }
    let refused = Some(refusal.clone());
    HOLDERS.put(ctx, &(ticket, number), &Holder { refused, ..holder });
    Ok(())
}

pub(crate) fn stopped(ctx: &ExecCtx, program: &ProgramId) -> Result<bool, Error> {
    let from = NAMES.stored(ctx, program)?;
    let mut range = WORK.prefix_of(&from);
    range.limit = Some(LISTED + 1);
    let owed = WORK.scan(ctx, range)?;
    let mut range = CALLER_GONE.prefix_of(&from);
    range.limit = Some(LISTED + 1);
    let unanswered = CALLER_GONE.scan(ctx, range)?;
    let more = owed.len().max(unanswered.len()) as u64 > LISTED;
    let gone = format!("{program} was removed before this was over");
    for ((_, work), _) in owed.into_iter().take(LISTED as usize) {
        end_work(ctx, program, work, WorkEnd::failed(gone.clone()))?;
    }
    for (_, ticket) in unanswered.into_iter().take(LISTED as usize) {
        if let Some(held) = held(ctx, ticket)? {
            bring_answer(ctx, held, never_answered(program), None)?;
        }
    }
    Ok(more)
}

pub(crate) fn held(ctx: &QueryCtx, ticket: Ticket) -> Result<Option<HeldCall>, Error> {
    let Some(held) = HELD.get(ctx, &ticket)? else {
        return Ok(None);
    };
    Ok(Some(HeldCall {
        caller: NAMES.now(ctx, &held.caller)?,
        target: NAMES.now(ctx, &held.target)?,
        ..held
    }))
}

fn now(ctx: &QueryCtx, holder: Holder) -> Result<Holder, Error> {
    let by = NAMES.now(ctx, &holder.by)?;
    Ok(Holder { by, ..holder })
}

pub(crate) fn waited(ctx: &QueryCtx, target: ProgramId, work: Vec<u8>) -> Result<bool, Error> {
    Ok(WORK.has(ctx, &(NAMES.stored(ctx, &target)?, work)))
}

/// The call that waits on something, its caller parked on it or its end asked for.
pub(crate) fn waiting(ctx: &QueryCtx, on: Awaited) -> Result<Option<OpenCall>, Error> {
    let ticket = match on {
        Awaited::Call(ticket) => Some(ticket),
        Awaited::Work { target, work } => first_that_waits(ctx, &target, work)?,
    };
    let Some(ticket) = ticket else {
        return Ok(None);
    };
    let parked = crate::rules::ticket(ctx, ticket)?;
    let held = held(ctx, ticket)?;
    let is_parked = parked.is_some();
    let later = held.as_ref().and_then(|held| held.later.clone());
    let made = parked.map(|row| (row.caller, row.target, row.opened));
    let made = made.or_else(|| held.map(|held| (held.caller, held.target, held.opened)));
    Ok(made.map(|(caller, target, opened)| OpenCall {
        ticket,
        caller,
        target,
        opened,
        parked: is_parked,
        later: later.map(|EndsLater { work, about, .. }| GoesOnAs { work, about }),
    }))
}

fn first_that_waits(
    ctx: &QueryCtx,
    target: &ProgramId,
    work: Vec<u8>,
) -> Result<Option<Ticket>, Error> {
    let Some(end) = WORK.get(ctx, &(NAMES.stored(ctx, target)?, work))? else {
        return Ok(None);
    };
    let mut calls = ENDS.prefix_of(&end);
    calls.limit = Some(1);
    Ok(ENDS.scan(ctx, calls)?.pop().map(|(_, ticket)| ticket))
}

pub(crate) fn held_from(
    ctx: &QueryCtx,
    target: ProgramId,
    after: Option<Ticket>,
    limit: u32,
) -> Result<Vec<HeldCall>, Error> {
    let from = NAMES.stored(ctx, &target)?;
    let mut range = HELD_FROM.prefix_of(&from);
    if let Some(after) = after {
        range = range.after(HELD_FROM.key(&(from, after)));
    }
    range.limit = Some(u64::from(limit));
    let mut listed = Vec::new();
    for (_, ticket) in HELD_FROM.scan(ctx, range)? {
        listed.extend(held(ctx, ticket)?);
    }
    Ok(listed)
}

pub(crate) fn holders(
    ctx: &QueryCtx,
    ticket: Ticket,
    after: Option<u32>,
    limit: u32,
) -> Result<Vec<Holder>, Error> {
    let mut range = HOLDERS.prefix_of(&ticket);
    if let Some(after) = after {
        range = range.after(HOLDERS.key(&(ticket, after)));
    }
    range.limit = Some(u64::from(limit));
    let rows = HOLDERS.scan(ctx, range)?;
    rows.into_iter()
        .map(|(_, holder)| now(ctx, holder))
        .collect()
}
