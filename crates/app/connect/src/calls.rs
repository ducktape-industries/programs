//! An op a connection sends on, and what comes of it. Its target sees the account alone, since the
//! product wrote it; one answered whole in a later run is sent on by connect, which gets the answer,
//! under a name connect gives it. `Beside`, sent right behind it, is heard first
//! only where the op has no answer yet: such an op, and one whose work goes on past its answer, is
//! kept under its access token and number until the product has read it or the connection ends.
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::Poll;

use ::program::awaiting::Call;
use ::program::kernel::refusal_from;
use ::program::{
    AccountNumber, Ctx, Error, ExecCtx, QueryCtx, already_exists, corrupt, wrong_state,
};
use abi::open::Open;
use awaits_role::{Answer, AwaitedCall, CallBrought, CallCame, Ends, Ticket, WorkEnd};

use crate::rules::{notes_a_reader_key, of_this_node, own};
use crate::state::{CALLS, CALLS_OF};
use crate::{CallGlance, CallRow, Op, PageRequest, PageRows, Stands};

pub(crate) fn sent_on(
    ctx: &Ctx,
    name: Vec<u8>,
    account: AccountNumber,
    target: &str,
    payload: Vec<u8>,
) -> Result<Call, Error> {
    let runs = ctx.runs_as(target)?;
    notes_a_reader_key(ctx, &runs, &payload)?;
    let asked_by_connect = pending_trait::sent_on(ctx, &runs, name, &payload);
    Ok(match asked_by_connect {
        Some(sent_on) => ctx.call_raw_as(account, target, sent_on.bytes()),
        None => ctx.carry_raw_as(account, target, payload),
    })
}

pub(crate) async fn send(
    ctx: Ctx,
    named: (Vec<u8>, u64),
    account: AccountNumber,
    target: String,
    payload: Vec<u8>,
) -> Result<(), Error> {
    if CALLS_OF.has(&ctx, &named) {
        let call = named.1;
        return Err(already_exists(format!(
            "this connection has a call {call} already: draw another number"
        )));
    }
    let op = payload.first().copied().into_iter().collect();
    let mut sent = sent_on(&ctx, abi::encode(&named), account, &target, payload)?;
    let ticket = sent.ticket()?;
    let held = AwaitedCall {
        program: target.clone(),
        ticket,
    };
    ctx.hold(held, CallBrought::to_op(|brought| Op::Brought { brought }))?;
    let mut row = CallRow {
        program: target,
        op,
        since: ctx.env().height,
        stands: Stands::Open,
    };
    if let Some(answer) = answered_at_once(&ctx, &mut sent).await {
        let output = answer?;
        row.stands = standing(&ctx, ticket, Ok(output.clone()))?;
        if let Stands::GoesOn { .. } = row.stands {
            keep(&ctx, &named, ticket, &row);
        }
        ctx.set_return_data(output);
        return Ok(());
    }
    keep(&ctx, &named, ticket, &row);
    answered(&ctx, ticket, sent.await.map_err(refusal_from))
}

async fn answered_at_once(ctx: &Ctx, sent: &mut Call) -> Option<Result<Vec<u8>, Error>> {
    let mut beside = ctx.call_raw(own(ctx), abi::encode(&Op::Beside));
    poll_fn(|context| {
        if let Poll::Ready(answer) = Pin::new(&mut *sent).poll(context) {
            return Poll::Ready(Some(answer));
        }
        Pin::new(&mut beside).poll(context).map(|_| None)
    })
    .await
}

fn keep(ctx: &ExecCtx, named: &(Vec<u8>, u64), ticket: Ticket, row: &CallRow) {
    CALLS_OF.put(ctx, named, &ticket);
    CALLS.put(ctx, &ticket, row);
}

fn standing(ctx: &ExecCtx, ticket: Ticket, answer: Answer) -> Result<Stands, Error> {
    let later = match &answer {
        Ok(_) => ctx.ends_later(ticket)?,
        Err(_) => None,
    };
    Ok(match (answer, later) {
        (Ok(output), Some(later)) => Stands::GoesOn {
            output,
            about: later.about,
        },
        (answer, _) => Stands::Over { answer, end: None },
    })
}

fn answered(ctx: &ExecCtx, ticket: Ticket, answer: Answer) -> Result<(), Error> {
    if let Some(mut row) = CALLS.get(ctx, &ticket)? {
        row.stands = standing(ctx, ticket, answer)?;
        CALLS.put(ctx, &ticket, &row);
    }
    Ok(())
}

fn ended(ctx: &ExecCtx, ticket: Ticket, end: WorkEnd) -> Result<(), Error> {
    if let Some(mut row) = CALLS.get(ctx, &ticket)? {
        let answer = match row.stands {
            Stands::GoesOn { output, .. } => Ok(output),
            Stands::Over { answer, .. } => answer,
            Stands::Open => Ok(Vec::new()),
        };
        let end = Some(end);
        row.stands = Stands::Over { answer, end };
        CALLS.put(ctx, &ticket, &row);
    }
    Ok(())
}

pub(crate) fn brought(ctx: &ExecCtx, brought: CallBrought) -> Result<(), Error> {
    let awaits = ctx.env().role(abi::role::AWAITS)?.clone();
    ctx.sent_by(&awaits)?;
    let ticket = brought.call.ticket;
    match brought.came {
        CallCame::Answer(answer) => answered(ctx, ticket, answer),
        CallCame::End(end) => ended(ctx, ticket, end),
    }
}

fn kept(ctx: &QueryCtx, ticket: Ticket) -> Result<CallRow, Error> {
    CALLS.get(ctx, &ticket)?.ok_or_else(|| {
        let key = ticket.to_be_bytes();
        corrupt("o/", &key, "names a call that is gone")
    })
}

pub(crate) fn handed(ctx: &ExecCtx, token: Vec<u8>, call: u64) -> Result<(), Error> {
    of_this_node(ctx, &token)?;
    let named = (token, call);
    let Some(ticket) = CALLS_OF.get(ctx, &named)? else {
        return Ok(());
    };
    match kept(ctx, ticket)?.stands {
        Stands::Over { .. } => {
            CALLS_OF.remove(ctx, &named);
            CALLS.remove(ctx, &ticket);
            Ok(())
        }
        Stands::Open | Stands::GoesOn { .. } => {
            Err(wrong_state(format!("more of call {call} is still to come")))
        }
    }
}

pub(crate) fn called(
    ctx: &QueryCtx,
    token: Vec<u8>,
    call: u64,
) -> Result<Option<Open<CallRow>>, Error> {
    of_this_node(ctx, &token)?;
    match CALLS_OF.get(ctx, &(token, call))? {
        Some(ticket) => Ok(Some(Open::from(kept(ctx, ticket)?))),
        None => Ok(None),
    }
}

pub(crate) fn calls(
    ctx: &QueryCtx,
    token: Vec<u8>,
    page: &PageRequest,
) -> Result<PageRows<Open<CallGlance>>, Error> {
    of_this_node(ctx, &token)?;
    let calls = CALLS_OF.range_of(ctx, &token, page)?;
    let glances =
        calls.try_map(|((_, call), ticket)| kept(ctx, ticket).map(|row| glance(call, row)))?;
    Ok(PageRows::from(glances))
}

fn glance(call: u64, row: CallRow) -> Open<CallGlance> {
    let (about, over) = match row.stands {
        Stands::Open => (None, false),
        Stands::GoesOn { about, .. } => (about, false),
        Stands::Over { .. } => (None, true),
    };
    Open::from(CallGlance {
        call,
        program: row.program,
        since: row.since,
        about,
        over,
    })
}

pub(crate) fn taken_along(ctx: &ExecCtx, from: &[u8], to: &[u8]) -> Result<(), Error> {
    for (named, ticket) in CALLS_OF.scan(ctx, CALLS_OF.prefix_of(&from.to_vec()))? {
        CALLS_OF.remove(ctx, &named);
        CALLS_OF.put(ctx, &(to.to_vec(), named.1), &ticket);
    }
    Ok(())
}

pub(crate) fn dropped(ctx: &ExecCtx, token: &[u8]) -> Result<(), Error> {
    for (named, ticket) in CALLS_OF.scan(ctx, CALLS_OF.prefix_of(&token.to_vec()))? {
        CALLS_OF.remove(ctx, &named);
        CALLS.remove(ctx, &ticket);
    }
    Ok(())
}
