//! A second program in the role `awaits`, for tests: a call is one row with everything known of it, from
//! before it runs until its end is brought, and an end goes out to all who asked at once, each in a run
//! of its own. It shares nothing with the awaits program but the role, and has no op or query beside it.
use abi::kernel::{self, awaits::FrameId, awaits::TicketRow};
use abi::open::Open;
use awaits_role::{
    Answer, Awaited, AwaitedCall, BringTo, CallBrought, CallCame, GoesOnAs, Op, OpenCall, Query,
    Reply, Ticket, WorkEnd,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::kernel::{error_from, refusal_from};
use program::schema::Table;
use program::tools::Tools;
use program::{
    Error, ExecCtx, MessageId, Outcome, Program, ProgramId, QueryCtx, unauthorized, wrong_state,
};
use scheduler_role::run_apart;
use std::collections::BTreeSet;
use store::Map;

const CALLS: Map<Ticket, Call> = Map::new("call/");
/// An answer that came before its caller waited, and the block it came in.
const EARLY: Map<Ticket, (ProgramId, u64)> = Map::new("early/");

#[derive(Clone, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Stands {
    /// Its end was asked for before it ran, which counts in the block it was asked in.
    ToCome,
    Waits(FrameId),
    /// Its caller is gone, and it was not answered.
    Left,
    Answered,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Call {
    stands: Stands,
    caller: ProgramId,
    target: ProgramId,
    opened: u64,
    later: Option<GoesOnAs>,
    asked: Vec<(ProgramId, BringTo)>,
}

pub struct Desk;

impl Program for Desk {
    const NAME: &'static str = "desk";
    const FILLS: &'static [&'static str] = &[abi::role::AWAITS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[CALLS.table(), EARLY.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Resolve { ticket, answer } => resolve(ctx, ticket, answer),
            Op::Stopped { program } => stopped(ctx, program),
            Op::Hold { call, to } => hold(ctx, call, to),
            Op::Later {
                ticket,
                work,
                about,
            } => later(ctx, ticket, work, about),
            Op::End { work, outcome } => {
                end_work(ctx, &ctx.env().sending_program()?, &work, &outcome)
            }
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        for (ticket, mut call) in all(ctx)? {
            let asked = call.asked.iter_mut().map(|(by, _)| by);
            for named in asked.chain([&mut call.caller, &mut call.target]) {
                if named == from {
                    *named = to.to_owned();
                }
            }
            CALLS.put(ctx, &ticket, &call);
        }
        Ok(())
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Awaits(kernel::awaits::Ask::Park {
                frame,
                program,
                calls,
            }) => park(ctx, frame, program, calls),
            kernel::Ask::Awaits(kernel::awaits::Ask::Resolve { ticket, answer }) => {
                resolve(ctx, ticket, answer)
            }
            kernel::Ask::Awaits(kernel::awaits::Ask::Close { frame }) => close(ctx, frame),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        match read {
            kernel::Read::Awaits(kernel::awaits::Read::Ticket { ticket }) => {
                let row = waiting(ctx, ticket)?;
                Ok(abi::encode(&kernel::awaits::Reply::Ticket(row)))
            }
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let Query::Waiting { on } = query;
        let waits = match on {
            Awaited::Call(ticket) => call(ctx, ticket)?.map(|call| (ticket, call)),
            Awaited::Work { target, work } => of_work(ctx, &target, &work)?.into_iter().next(),
        };
        let waits = waits.filter(|(_, call)| call.stands != Stands::ToCome);
        let open = waits.map(|(ticket, call)| OpenCall {
            ticket,
            caller: call.caller,
            target: call.target,
            opened: call.opened,
            parked: matches!(call.stands, Stands::Waits(_)),
            later: call.later,
        });
        Ok(Reply::Waiting(open.map(|open| Open::of(&open))))
    }
}

fn all(ctx: &QueryCtx) -> Result<Vec<(Ticket, Call)>, Error> {
    CALLS.scan(ctx, CALLS.prefix_of(&()))
}

fn call(ctx: &QueryCtx, ticket: Ticket) -> Result<Option<Call>, Error> {
    let this_block = ctx.env().height;
    let stale = |call: &Call| call.stands == Stands::ToCome && call.opened != this_block;
    Ok(CALLS.get(ctx, &ticket)?.filter(|call| !stale(call)))
}

fn waiting(ctx: &QueryCtx, ticket: Ticket) -> Result<Option<TicketRow>, Error> {
    let Some(call) = call(ctx, ticket)? else {
        return Ok(None);
    };
    Ok(match call.stands {
        Stands::Waits(frame) => Some(TicketRow {
            ticket,
            frame,
            caller: call.caller,
            target: call.target,
            opened: call.opened,
        }),
        _ => None,
    })
}

fn of_work(ctx: &QueryCtx, target: &str, work: &[u8]) -> Result<Vec<(Ticket, Call)>, Error> {
    let mut calls = all(ctx)?;
    calls.retain(|(_, call)| {
        let later = call.later.as_ref();
        call.target == target && later.is_some_and(|later| later.work == work)
    });
    Ok(calls)
}

fn park(
    ctx: &ExecCtx,
    frame: FrameId,
    program: ProgramId,
    calls: Vec<kernel::awaits::Call>,
) -> Result<(), Error> {
    ctx.env().kernel()?;
    let opened = ctx.env().height;
    for asked in calls {
        let answered = EARLY.get(ctx, &asked.ticket)?;
        if answered == Some((asked.target.clone(), opened)) {
            return Err(wrong_state(format!(
                "{} answered call {} before its caller waited for it",
                asked.target, asked.ticket
            )));
        }
        let before = call(ctx, asked.ticket)?;
        let opens = Call {
            stands: Stands::Waits(frame),
            caller: program.clone(),
            target: asked.target,
            opened,
            later: before.as_ref().and_then(|call| call.later.clone()),
            asked: before.map(|call| call.asked).unwrap_or_default(),
        };
        CALLS.put(ctx, &asked.ticket, &opens);
    }
    let of_the_frame = |(_, call): &(Ticket, Call)| call.stands == Stands::Waits(frame);
    let waits = all(ctx)?.iter().any(of_the_frame);
    match waits {
        true => Ok(()),
        false => Err(wrong_state(format!("frame {frame} awaits nothing"))),
    }
}

fn close(ctx: &ExecCtx, frame: FrameId) -> Result<(), Error> {
    ctx.env().kernel()?;
    for (ticket, mut call) in all(ctx)? {
        let of_another = call.stands != Stands::Waits(frame);
        if of_another {
            continue;
        }
        call.stands = Stands::Left;
        keep(ctx, ticket, &call);
    }
    Ok(())
}

/// A call goes once nobody waits for its answer or its end.
fn keep(ctx: &ExecCtx, ticket: Ticket, call: &Call) {
    let waits = matches!(call.stands, Stands::Waits(_)) || !call.asked.is_empty();
    match waits {
        true => CALLS.put(ctx, &ticket, call),
        false => CALLS.remove(ctx, &ticket),
    }
}

fn hold(ctx: &ExecCtx, asked: AwaitedCall, to: BringTo) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let known = call(ctx, asked.ticket)?.filter(|call| call.target == asked.program);
    let mut holds = known.unwrap_or(Call {
        stands: Stands::ToCome,
        caller: by.clone(),
        target: asked.program,
        opened: ctx.env().height,
        later: None,
        asked: Vec::new(),
    });
    holds.asked.push((by, to));
    CALLS.put(ctx, &asked.ticket, &holds);
    Ok(())
}

fn later(ctx: &ExecCtx, ticket: Ticket, work: Vec<u8>, about: Option<String>) -> Result<(), Error> {
    let by = ctx.env().sending_program()?;
    let to_say = |call: &Call| call.target == by && call.later.is_none() && !call.asked.is_empty();
    let Some(mut goes_on) = call(ctx, ticket)?.filter(to_say) else {
        return Ok(());
    };
    if goes_on.stands == Stands::ToCome {
        goes_on.stands = Stands::Answered;
    }
    goes_on.later = Some(GoesOnAs { work, about });
    CALLS.put(ctx, &ticket, &goes_on);
    Ok(())
}

fn resolve(ctx: &ExecCtx, ticket: Ticket, answer: Answer) -> Result<(), Error> {
    let open = call(ctx, ticket)?;
    let Some((frame, mut answered)) = open.clone().and_then(|call| match call.stands {
        Stands::Waits(frame) => Some((frame, call)),
        _ => None,
    }) else {
        let Ok(by) = ctx.env().sending_program() else {
            return Ok(());
        };
        let left = open.filter(|call| call.stands == Stands::Left && call.target == by);
        return match left {
            Some(call) => ended_or_goes_on(ctx, ticket, call, answer, None),
            None => {
                EARLY.put(ctx, &ticket, &(by, ctx.env().height));
                Ok(())
            }
        };
    };
    if ctx.sent_by(&answered.target).is_err() {
        return Err(unauthorized(format!(
            "only {} answers call {ticket}",
            answered.target
        )));
    }
    answered.stands = Stands::Answered;
    let heard = answered.caller.clone();
    ended_or_goes_on(ctx, ticket, answered, answer.clone(), Some(heard))?;
    ctx.resume(frame, ticket, answer.map_err(error_from))
}

/// `heard` is the program whose waiting run takes the answer itself.
fn ended_or_goes_on(
    ctx: &ExecCtx,
    ticket: Ticket,
    mut call: Call,
    answer: Answer,
    heard: Option<ProgramId>,
) -> Result<(), Error> {
    let goes_on = call.later.is_some() && answer.is_ok();
    call.stands = Stands::Answered;
    match goes_on {
        true => keep(ctx, ticket, &call),
        false => CALLS.remove(ctx, &ticket),
    }
    let caller = call.caller.clone();
    for (by, to) in call.asked.clone() {
        let has_it = heard.as_ref() == Some(&by);
        let not_its_answer = goes_on && (by != caller || matches!(to, BringTo::Work(_)));
        if has_it || not_its_answer {
            continue;
        }
        bring(
            ctx,
            (ticket, &call.target),
            by,
            to,
            CallCame::Answer(answer.clone()),
        )?;
    }
    Ok(())
}

fn end_work(ctx: &ExecCtx, by: &str, work: &[u8], outcome: &WorkEnd) -> Result<(), Error> {
    for (ticket, mut call) in of_work(ctx, by, work)? {
        call.later = None;
        let asked = std::mem::take(&mut call.asked);
        keep(ctx, ticket, &call);
        for (holder, to) in asked {
            let came = CallCame::End(outcome.clone());
            bring(ctx, (ticket, by), holder, to, came)?;
        }
    }
    Ok(())
}

fn bring(
    ctx: &ExecCtx,
    (ticket, target): (Ticket, &str),
    by: ProgramId,
    to: BringTo,
    came: CallCame,
) -> Result<(), Error> {
    match (to, came) {
        (BringTo::Me(start), came) => {
            let call = AwaitedCall {
                program: target.to_owned(),
                ticket,
            };
            let brought = abi::encode(&CallBrought { call, came });
            run_apart(ctx, by, [start, brought].concat());
            Ok(())
        }
        (BringTo::Work(work), CallCame::End(outcome)) => end_work(ctx, &by, &work, &outcome),
        (BringTo::Work(work), CallCame::Answer(answer)) => {
            end_work(ctx, &by, &work, &WorkEnd::of_answer(target, answer))
        }
    }
}

fn runs(ctx: &QueryCtx, program: &ProgramId) -> Result<bool, Error> {
    let (_, entry) = ctx.ask_role(programs_role::ask::Program(program.clone()))?;
    Ok(entry.is_some())
}

/// A frame takes one answer a run, so one that waits for two of them hears the second in the next.
fn stopped(ctx: &ExecCtx, program: ProgramId) -> Result<(), Error> {
    if runs(ctx, &program)? {
        return Err(wrong_state(format!("{program} runs, and answers itself")));
    }
    let refusal = refusal_from(wrong_state(format!(
        "{program} stopped while it owed this answer"
    )));
    let gone = WorkEnd::failed(format!("{program} was removed before this was over"));
    let mut resumed = BTreeSet::new();
    let mut more = false;
    for (ticket, call) in all(ctx)? {
        if call.target != program {
            continue;
        }
        let answer = || Err(refusal.clone());
        match (&call.stands, &call.later) {
            (Stands::Waits(frame), _) => {
                let frame = *frame;
                if !resumed.insert(frame) {
                    more = true;
                    continue;
                }
                let heard = Some(call.caller.clone());
                ended_or_goes_on(ctx, ticket, call, answer(), heard)?;
                ctx.resume(frame, ticket, answer().map_err(error_from))?;
            }
            (_, Some(later)) => end_work(ctx, &program, &later.work, &gone)?,
            (Stands::Left, None) => ended_or_goes_on(ctx, ticket, call, answer(), None)?,
            _ => {}
        }
    }
    if more {
        let again = abi::encode(&Op::Stopped { program });
        run_apart(ctx, ctx.env().program.clone(), again);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
