//! An op the command of a workspace call harness routed sends as the call's agent: sent once per
//! ask as network_call sends one, never to harness or identity, and kept under the conversation's
//! open tool call that routed the call, which must be the agent's own.
#[cfg(test)]
mod tests;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, invalid, unauthorized};
use serde_json::Value;
use store::{PageRequest, PageResponse};
use workspace::{Carried, CarriedAnswer, CarriedRequest};

use crate::calls::{refusal, written};
use crate::state::{CALLS, CARRIED, CARRIED_ASKS, CARRIED_COUNT, THREADS};
use crate::tools::Write;
use crate::tools::interface::{answered, encoded, read_as};
use crate::{CallState, CarriedOp};

pub(crate) fn routed(
    want: workspace::Want,
    call: workspace::Call,
    delivery: workspace::Delivery,
    thread: u64,
    at: &str,
) -> workspace::Op {
    let runs_a_command = matches!(call.tool, workspace::Tool::Bash { .. });
    match runs_a_command {
        true => workspace::Op::RouteCarrying {
            want,
            call,
            delivery,
            wait: None,
            carry: crate::carried_as(thread, at),
        },
        false => workspace::Op::Route {
            want,
            call,
            delivery,
            wait: None,
        },
    }
}

pub(crate) async fn carried(
    ctx: &Ctx,
    thread: u64,
    call: String,
    carried: Carried,
) -> Result<(), Error> {
    let sender = ctx.env().sending_program()?;
    let from_workspace = ctx.same_program(&sender, workspace::PROGRAM)?;
    if !from_workspace {
        return Err(unauthorized(format!(
            "an op a workspace call carries comes from {}, not {sender}",
            workspace::PROGRAM
        )));
    }
    agents_open_call(ctx, thread, &call, carried.agent)?;
    let answer = match &carried.request {
        CarriedRequest::Query(query) => {
            let read = json_of(query)
                .and_then(|query| read_as(ctx, carried.agent, carried.program.clone(), &query));
            answer_of(read)
        }
        CarriedRequest::Op(op) => match answered_before(ctx, thread, &call, &carried.ask)? {
            Some(answer) => answer,
            None => {
                let (seq, mut row) = sending(ctx, thread, &call, &carried, op)?;
                let answer = answer_of(sent(ctx, thread, &call, &carried, op).await);
                row.answer = Some(answer.clone());
                CARRIED.put(ctx, &(thread, call, seq), &row);
                answer
            }
        },
    };
    ctx.set_return_data(abi::encode(&answer));
    Ok(())
}

fn agents_open_call(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    agent: AccountNumber,
) -> Result<(), Error> {
    let owner = THREADS.get(ctx, &thread)?.map(|row| row.agent);
    let state = CALLS
        .get(ctx, &(thread, call.to_owned()))?
        .map(|row| row.state);
    let writing = state == Some(CallState::Writing);
    if owner != Some(agent) || !writing {
        return Err(unauthorized(format!(
            "conversation {thread} is not agent {agent}'s with call {call} open, so nothing is carried under it"
        )));
    }
    Ok(())
}

fn answered_before(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
    ask: &str,
) -> Result<Option<CarriedAnswer>, Error> {
    let asked = (thread, call.to_owned(), ask.to_owned());
    let Some(seq) = CARRIED_ASKS.get(ctx, &asked)? else {
        return Ok(None);
    };
    let row = CARRIED.get(ctx, &(thread, call.to_owned(), seq))?;
    let answer = row.and_then(|row| row.answer).unwrap_or_else(|| {
        CarriedAnswer::Refused(format!(
            "ask {ask} was sent under call {call} and its answer is not kept yet, so it is not sent again"
        ))
    });
    Ok(Some(answer))
}

fn sending(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    carried: &Carried,
    op: &str,
) -> Result<(u64, CarriedOp), Error> {
    let at = (thread, call.to_owned());
    let seq = CARRIED_COUNT.get(ctx, &at)?.unwrap_or(0);
    CARRIED_COUNT.put(ctx, &at, &(seq + 1));
    CARRIED_ASKS.put(ctx, &(thread, call.to_owned(), carried.ask.clone()), &seq);
    let row = CarriedOp {
        height: ctx.env().height,
        call: carried.call,
        program: carried.program.clone(),
        op: op.to_owned(),
        answer: None,
    };
    CARRIED.put(ctx, &(thread, call.to_owned(), seq), &row);
    Ok((seq, row))
}

fn json_of(text: &str) -> Result<Value, Error> {
    serde_json::from_str(text).map_err(|fault| invalid(format!("not JSON: {fault}")))
}

fn answer_of(said: Result<Value, Error>) -> CarriedAnswer {
    match said {
        Ok(value) => CarriedAnswer::Answered(value.to_string()),
        Err(error) => CarriedAnswer::Refused(refusal(&error)),
    }
}

async fn sent(
    ctx: &Ctx,
    thread: u64,
    call: &str,
    carried: &Carried,
    op: &str,
) -> Result<Value, Error> {
    keeps_no_one(ctx, &carried.program)?;
    let op = json_of(op)?;
    let payload = encoded(ctx, &carried.program, &op)?;
    let write = Write {
        target: carried.program.clone(),
        payload: payload.clone(),
        rollback: false,
    };
    let output = written(ctx, carried.agent, thread, call, vec![write]).await?;
    Ok(answered(ctx, &carried.program, &payload, &output))
}

fn keeps_no_one(ctx: &QueryCtx, program: &str) -> Result<(), Error> {
    let env = ctx.env();
    let is_harness = ctx.same_program(program, &env.program)?;
    let is_identity = ctx.same_program(program, env.role(abi::role::IDENTITY)?)?;
    let keeps_who_an_agent_is = is_harness | is_identity;
    if keeps_who_an_agent_is {
        return Err(unauthorized(format!(
            "{program} keeps who an agent is, so its ops are sent from the agent's own turn, never from a workspace"
        )));
    }
    Ok(())
}

pub(crate) fn carried_by(
    ctx: &QueryCtx,
    thread: u64,
    call: String,
    page: &PageRequest,
) -> Result<PageResponse<CarriedOp>, Error> {
    CARRIED
        .range_of(ctx, &(thread, call), page)?
        .try_map(|(_, row)| Ok(row))
}
