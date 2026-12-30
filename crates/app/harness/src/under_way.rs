//! Work an agent's op started that goes on after its first answer. Before each op an agent sends, harness
//! asks awaits for its end; an op still open once it is answered is kept here under the conversation
//! that sent it, and its end is told there as one message, whatever program it came from.
use ::program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx};
use awaits_contract::{
    Answer, AwaitedCall, CallBrought, CallCame, Ends, HeldCall, Ticket, WorkEnd,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use serde_json::Value;
use store::{Counted, Map, PageRequest, PageResponse, Set};

use crate::bookings::{Reach, note, reach, tell};
use crate::calls::refusal;
use crate::let_go::OWN;
use crate::state::{BOOKINGS, CALLS, LIVE, RETRIES};
use crate::{HarnessNotice, Op, UnderWay, UnderWayOf, WaitFor, Waiter};

/// What a call sent, for as long as its first answer is out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sent {
    ticket: Ticket,
    program: ProgramId,
    op: Vec<u8>,
}

/// The op of another program that work under way runs for its caller, such as one sent to another
/// network: what the work ends with is that op's answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Runs {
    program: ProgramId,
    op: Vec<u8>,
}

/// Where a call's answer stands once the run that sent it may be gone.
pub(crate) enum Standing {
    /// awaits brings it as an op of harness's own.
    Comes,
    /// The run that sent it is not gone yet.
    Undecided,
    /// Nothing holds it any more.
    Lost,
}

pub(crate) const SENT: Map<(u64, String, u64), Sent> = Map::new("sent/");
pub(crate) const UNDER_WAY: Map<Ticket, UnderWay> = Map::new("under-way/");
pub(crate) const RUNS: Map<Ticket, Runs> = Map::new("under-way-runs/");
pub(crate) const UNDER_WAY_IN: Set<(u64, Ticket)> = Set::new("under-way-in/");
pub(crate) const UNDER_WAY_OF: Counted<AccountNumber, Ticket> =
    Counted::new("under-way-of/", "under-way-of-count/");

pub(crate) fn sending(
    ctx: &ExecCtx,
    agent: AccountNumber,
    waiter: &Waiter,
    call: &AwaitedCall,
    op: Vec<u8>,
    runs: Option<(ProgramId, Vec<u8>)>,
) -> Result<(), Error> {
    if let Some((program, op)) = runs {
        let op = crate::calls::said_by(&op);
        RUNS.put(ctx, &call.ticket, &Runs { program, op });
    }
    if let Some(key) = sent_by(waiter) {
        let sent = Sent {
            ticket: call.ticket,
            program: call.program.clone(),
            op,
        };
        SENT.put(ctx, &key, &sent);
    }
    let waiter = waiter.clone();
    let to = CallBrought::to_op(|brought| Op::Brought {
        waiter,
        agent,
        brought,
    });
    ctx.hold(call.clone(), to)
}

fn sent_by(waiter: &Waiter) -> Option<(u64, String, u64)> {
    match waiter {
        Waiter::Call { thread, call, at } => Some((*thread, call.clone(), *at)),
        Waiter::Run { .. } => None,
    }
}

pub(crate) fn unsent(ctx: &ExecCtx, waiter: &Waiter) {
    if let Some(key) = sent_by(waiter) {
        SENT.remove(ctx, &key);
    }
}

/// Nothing holds the call's answer any more, so no end of it comes either.
pub(crate) fn lost(ctx: &ExecCtx, waiter: &Waiter) -> Result<(), Error> {
    if let Some(key) = sent_by(waiter)
        && let Some(sent) = SENT.get(ctx, &key)?
    {
        SENT.remove(ctx, &key);
        RUNS.remove(ctx, &sent.ticket);
    }
    Ok(())
}

/// The call is answered: what goes on after that is kept until its end comes.
pub(crate) fn answered(
    ctx: &ExecCtx,
    agent: AccountNumber,
    waiter: &Waiter,
    call: &AwaitedCall,
    taken: bool,
) -> Result<Option<UnderWay>, Error> {
    let later = match taken {
        true => ctx.ends_later(call.ticket)?,
        false => None,
    };
    let Some(later) = later else {
        RUNS.remove(ctx, &call.ticket);
        return Ok(None);
    };
    let (made_in, tool) = match waiter {
        Waiter::Call { thread, call, .. } => {
            let row = CALLS.get(ctx, &(*thread, call.clone()))?;
            (Some(*thread), row.map(|row| row.tool))
        }
        Waiter::Run { entry } => {
            let booking = BOOKINGS.get(ctx, entry)?;
            (booking.and_then(|booking| booking.thread), None)
        }
    };
    let conversation = match reach(ctx, agent, made_in)? {
        Reach::Row(row) => Some(row.id),
        Reach::Closed(_) | Reach::Nowhere => None,
    };
    let row = UnderWay {
        ticket: call.ticket,
        program: call.program.clone(),
        waiter: waiter.clone(),
        agent,
        conversation,
        tool,
        about: linked(ctx, later.about),
        since: ctx.env().height,
    };
    keep(ctx, &row)?;
    Ok(Some(row))
}

fn linked(ctx: &QueryCtx, said: Option<String>) -> Option<String> {
    let said = said?;
    let network = crate::agents::network(ctx).ok();
    let link = network.and_then(|network| ducklink::on_chain(&network, &said));
    link.or(Some(said))
}

fn keep(ctx: &ExecCtx, row: &UnderWay) -> Result<(), Error> {
    UNDER_WAY.put(ctx, &row.ticket, row);
    if let Some(conversation) = row.conversation {
        UNDER_WAY_IN.insert(ctx, &(conversation, row.ticket));
    }
    UNDER_WAY_OF.keep(ctx, &(row.agent, row.ticket), true)
}

fn taken(ctx: &ExecCtx, ticket: Ticket) -> Result<Option<UnderWay>, Error> {
    RUNS.remove(ctx, &ticket);
    let row = UNDER_WAY.get(ctx, &ticket)?;
    if let Some(row) = &row {
        UNDER_WAY.remove(ctx, &ticket);
        if let Some(conversation) = row.conversation {
            UNDER_WAY_IN.remove(ctx, &(conversation, ticket));
        }
        UNDER_WAY_OF.keep(ctx, &(row.agent, ticket), false)?;
    }
    Ok(row)
}

pub(crate) fn carried(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, ticket) in UNDER_WAY_IN.scan(ctx, UNDER_WAY_IN.prefix_of(&from))? {
        UNDER_WAY_IN.remove(ctx, &(from, ticket));
        if let Some(row) = UNDER_WAY.get(ctx, &ticket)? {
            let conversation = Some(to);
            let row = UnderWay {
                conversation,
                ..row
            };
            keep(ctx, &row)?;
        }
    }
    Ok(())
}

pub(crate) fn followed(answer: String, started: &[UnderWay]) -> String {
    if started.is_empty() {
        return answer;
    }
    let what: Vec<&str> = started
        .iter()
        .map(|row| row.about.as_deref().unwrap_or(&row.program))
        .collect();
    let says = format!(
        "Not done yet, so tell nobody that it is: this is the first answer, and the work goes on: {}. How it ends comes to this conversation by itself, as one message.",
        what.join(", ")
    );
    match serde_json::from_str::<Value>(&answer) {
        Ok(Value::Object(mut fields)) => {
            fields.insert("under_way".to_owned(), Value::String(says));
            Value::Object(fields).to_string()
        }
        Ok(_) | Err(_) => format!("{answer}\n{says}"),
    }
}

pub(crate) fn standing(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Standing, Error> {
    let Some(sent) = SENT.get(ctx, &(thread, call.to_owned(), OWN))? else {
        return Ok(Standing::Lost);
    };
    if is_waited_for(ctx, sent.ticket)? {
        return Ok(Standing::Undecided);
    }
    Ok(match held(ctx, sent.ticket)? {
        Some(_) => Standing::Comes,
        None => Standing::Lost,
    })
}

/// Whether what comes about now is the doing of the reply a conversation is being given: an op that a
/// call of it sent runs this moment. An op runs with all it has other programs do before its caller goes
/// on, so until then awaits holds no ticket of it. One whose answer is only out, as a long command's is,
/// has one.
pub(crate) fn is_its_own_doing(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    for ((_, call, _), sent) in SENT.scan(ctx, SENT.prefix_of(&thread))? {
        let made_as = crate::gather::origin(ctx, thread, &call)?;
        let by_this_reply = LIVE.index_of(ctx, thread, &made_as)?.is_some();
        if by_this_reply && runs_now(ctx, sent.ticket)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn runs_now(ctx: &QueryCtx, ticket: Ticket) -> Result<bool, Error> {
    if is_waited_for(ctx, ticket)? {
        return Ok(false);
    }
    let this_block = ctx.env().height;
    let ran_before = |held: HeldCall| held.parked || held.opened < this_block;
    Ok(!held(ctx, ticket)?.is_some_and(ran_before))
}

fn is_waited_for(ctx: &QueryCtx, ticket: Ticket) -> Result<bool, Error> {
    let env = ctx.env();
    let awaits = env.role(abi::role::AWAITS)?;
    match ctx.query(awaits.clone(), &awaits_contract::Query::Ticket { ticket })? {
        awaits_contract::Reply::Ticket(row) => Ok(row.is_some()),
        other => Err(::program::unexpected_reply(awaits, "Ticket", &other)),
    }
}

fn held(ctx: &QueryCtx, ticket: Ticket) -> Result<Option<HeldCall>, Error> {
    let env = ctx.env();
    let awaits = env.role(abi::role::AWAITS)?;
    match ctx.query(awaits.clone(), &awaits_contract::Query::Held { ticket })? {
        awaits_contract::Reply::Held(held) => Ok(held),
        other => Err(::program::unexpected_reply(awaits, "Held", &other)),
    }
}

pub(crate) async fn brought(
    ctx: &Ctx,
    waiter: Waiter,
    agent: AccountNumber,
    brought: CallBrought,
) -> Result<(), Error> {
    let awaits = ctx.env().role(abi::role::AWAITS)?.clone();
    ctx.sent_by(&awaits)?;
    match brought.came {
        CallCame::Answer(answer) => answer_came(ctx, waiter, agent, brought.call, answer).await,
        CallCame::End(outcome) => ended(ctx, waiter, agent, brought.call, outcome).await,
    }
}

async fn ended(
    ctx: &Ctx,
    waiter: Waiter,
    agent: AccountNumber,
    call: AwaitedCall,
    outcome: WorkEnd,
) -> Result<(), Error> {
    let said = match (&outcome.data, RUNS.get(ctx, &call.ticket)?) {
        (Some(output), Some(Runs { program, op })) => {
            let answer = crate::tools::interface::answered(ctx, &program, &op, output);
            format!("{}\n{answer}", outcome.said)
        }
        _ => outcome.said,
    };
    let outcome = WorkEnd {
        said,
        link: linked(ctx, outcome.link),
        ..outcome
    };
    let made_in = match &waiter {
        Waiter::Call { thread, .. } => Some(*thread),
        Waiter::Run { .. } => None,
    };
    let of = taken(ctx, call.ticket)?.unwrap_or(UnderWay {
        ticket: call.ticket,
        program: call.program,
        waiter,
        agent,
        conversation: made_in,
        tool: None,
        about: None,
        since: ctx.env().height,
    });
    let conversation = of.conversation;
    let its_command_runs = match &of.waiter {
        Waiter::Call { thread, call, at } if *at != OWN => {
            crate::watches::streams(ctx, *thread, call)?
        }
        Waiter::Call { .. } | Waiter::Run { .. } => false,
    };
    let notice = HarnessNotice::WorkEnded { of, outcome };
    match its_command_runs {
        true => note(ctx, agent, conversation, notice).map(drop),
        false => tell(ctx, agent, conversation, notice).await,
    }
}

async fn answer_came(
    ctx: &Ctx,
    waiter: Waiter,
    agent: AccountNumber,
    call: AwaitedCall,
    answer: Answer,
) -> Result<(), Error> {
    let sent = match sent_by(&waiter) {
        Some(key) => SENT.get(ctx, &key)?,
        None => None,
    };
    unsent(ctx, &waiter);
    let op = sent.map(|sent| sent.op).unwrap_or_default();
    if let (Ok(output), Waiter::Call { thread, .. }) = (&answer, &waiter)
        && crate::uploads::puts(ctx, &call.program, &op)?
    {
        crate::uploads::sent(ctx, *thread, agent, output)?;
    }
    let said = answer.map(|output| {
        crate::tools::interface::answered(ctx, &call.program, &op, &output).to_string()
    });
    let started = answered(ctx, agent, &waiter, &call, said.is_ok())?;
    let said = said.map_err(|refused| refusal(&::program::kernel::error_from(refused)));
    match waiter {
        Waiter::Run { entry } => crate::bookings::answered_late(ctx, entry, said).await,
        Waiter::Call { thread, call, at } if at == OWN => {
            let follows: Vec<UnderWay> = started.into_iter().collect();
            let said = said.map(|answer| followed(answer, &follows));
            crate::calls::answered_late(ctx, thread, &call, said).await
        }
        Waiter::Call { thread, call, at } => {
            crate::carried::answered_late(ctx, thread, call, at, said)
        }
    }
}

pub(crate) fn under_way(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<UnderWay>, Error> {
    let page = UNDER_WAY_IN.range_of(ctx, &thread, page)?;
    page.try_map(|(_, ticket)| {
        UNDER_WAY.get(ctx, &ticket)?.ok_or_else(|| {
            ::program::corrupt(
                "under-way-in",
                &ticket.to_be_bytes(),
                "names work that is gone",
            )
        })
    })
}

pub(crate) fn under_way_of(ctx: &QueryCtx, agent: AccountNumber) -> Result<UnderWayOf, Error> {
    let newest = match UNDER_WAY_OF.last(ctx, &agent)? {
        Some(ticket) => UNDER_WAY.get(ctx, &ticket)?,
        None => None,
    };
    let count = UNDER_WAY_OF.count(ctx, &agent)?;
    Ok(UnderWayOf { count, newest })
}

pub(crate) fn waited(ctx: &QueryCtx, conversation: u64) -> Result<Option<WaitFor>, Error> {
    let newest = UNDER_WAY_IN.prefix_of(&conversation).reverse().limit(1);
    let newest = UNDER_WAY_IN.scan(ctx, newest)?.into_iter().next();
    let Some((_, ticket)) = newest else {
        let model = match RETRIES.has(ctx, &conversation) {
            true => crate::model_program::of_conversation(ctx, conversation)?,
            false => None,
        };
        return Ok(model.map(|program| WaitFor::Work {
            program,
            about: None,
        }));
    };
    let row = UNDER_WAY.get(ctx, &ticket)?;
    Ok(row.map(|row| WaitFor::Work {
        program: row.program,
        about: row.about,
    }))
}
