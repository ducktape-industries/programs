//! What the command of a bash call harness routed sends and reads as the call's agent while it runs:
//! an op, handed on by workspace and sent once per ask as network_call sends one, never to harness
//! or identity; and a query, asked by the node the command is on, off the block path.
#[cfg(test)]
mod tests;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};
use serde_json::Value;
use store::{PageRequest, PageResponse};
use workspace::{Carried, CarriedAnswer, CarriedQuery, CarriedRequest};

use crate::CarriedOp;
use crate::calls::{refusal, written};
use crate::let_go::OWN;
use crate::state::{CARRIED, CARRIED_ASKS, CARRIED_COUNT};
use crate::threads::lasting;
use crate::tools::Write;
use crate::tools::interface::{answered, encoded, read_as};
use crate::tools::left::Leaves;

pub(crate) struct Machine {
    pub(crate) node: Option<Vec<u8>>,
    pub(crate) want: workspace::Want,
}

pub(crate) fn routed(
    Machine { node, want }: Machine,
    call: workspace::ToolCall,
    delivery: workspace::Delivery,
    wait: Option<u64>,
    thread: u64,
    at: &str,
) -> workspace::Op {
    let carries = runs_a_command(&call.tool);
    workspace::Op::RouteAsking {
        node,
        want,
        call,
        delivery,
        wait,
        carry: carries.then(|| crate::carried_as(thread, at)),
        reads: carries.then(crate::reads_as),
    }
}

/// `write` as harness sends it. A call to workspace that is answered whole, written by the agent
/// itself or by a tool file's step, goes with harness's own prefixes and never with any it named, so
/// the command of either reaches the network as its agent.
pub(crate) fn carrying(
    ctx: &QueryCtx,
    write: Write,
    thread: u64,
    at: &str,
) -> Result<Write, Error> {
    if !ctx.same_program(&write.target, workspace::PROGRAM)? {
        return Ok(write);
    }
    let payload = with_prefixes(write.payload, thread, at);
    Ok(Write { payload, ..write })
}

fn with_prefixes(payload: Vec<u8>, thread: u64, at: &str) -> Vec<u8> {
    use workspace::Op;
    let Ok(
        Op::RouteTo {
            node,
            want,
            call,
            delivery,
            wait,
            ..
        }
        | Op::RouteAsking {
            node,
            want,
            call,
            delivery,
            wait,
            ..
        },
    ) = abi::decode(&payload)
    else {
        return payload;
    };
    let machine = Machine { node, want };
    abi::encode(&routed(machine, call, delivery, wait, thread, at))
}

fn runs_a_command(tool: &workspace::Tool) -> bool {
    matches!(tool, workspace::Tool::Bash { .. })
}

pub(crate) fn command_reads(ctx: &QueryCtx, read: CarriedQuery) -> Result<CarriedAnswer, Error> {
    let agent = commanding(ctx, read.call)?;
    let query = json_of(&read.query);
    let said = query.and_then(|query| read_as(ctx, agent, read.program, &query));
    Ok(answer_of(said))
}

fn commanding(ctx: &QueryCtx, call: u64) -> Result<AccountNumber, Error> {
    let node = ctx.env().signer()?;
    let asked = workspace::Query::Request { id: call };
    let workspace::Reply::Request(row) = ctx.query(workspace::PROGRAM, &asked)? else {
        return Err(invalid("workspace answered Request with another reply"));
    };
    let Some(row) = row else {
        return Err(not_found(format!(
            "workspace call {call} is not open, so nothing is read for its command"
        )));
    };
    let calling: workspace::Calling =
        abi::decode(&row.ask).map_err(::program::kernel::error_from)?;
    let ours = ctx.same_program(&row.requester, &ctx.env().program)?;
    if row.node != node || !ours || !runs_a_command(&calling.call.tool) {
        return Err(unauthorized(format!(
            "workspace call {call} is not a command harness routed to the node that asks"
        )));
    }
    Ok(calling.agent)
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
    agents_conversation(ctx, thread, carried.agent)?;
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
                let answer = answer_of(sent(ctx, thread, &call, OWN + 1 + seq, &carried, op).await);
                row.answer = Some(answer.clone());
                CARRIED.put(ctx, &(thread, call, seq), &row);
                answer
            }
        },
    };
    ctx.set_return_data(abi::encode(&answer));
    Ok(())
}

fn agents_conversation(ctx: &QueryCtx, thread: u64, agent: AccountNumber) -> Result<(), Error> {
    let owner = lasting(ctx, thread)?.map(|one| one.agent);
    if owner != Some(agent) {
        return Err(unauthorized(format!(
            "conversation {thread} is not agent {agent}'s, so nothing its commands send is carried under it"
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
    at: u64,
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
    let writes = vec![write];
    let left = Leaves::of(ctx, &writes)?;
    let wrote = written(ctx, carried.agent, thread, call, at, writes).await;
    let wrote = wrote.map_err(|refused| refused.error)?;
    left.end_custody(ctx, carried.agent).await?;
    Ok(answered(ctx, &carried.program, &payload, &wrote.output))
}

pub(crate) fn answered_late(
    ctx: &ExecCtx,
    thread: u64,
    call: String,
    at: u64,
    said: Result<String, String>,
) -> Result<(), Error> {
    let key = (thread, call, at.saturating_sub(OWN + 1));
    let Some(mut row) = CARRIED.get(ctx, &key)? else {
        return Ok(());
    };
    row.answer = Some(match said {
        Ok(value) => CarriedAnswer::Answered(value),
        Err(why) => CarriedAnswer::Refused(why),
    });
    CARRIED.put(ctx, &key, &row);
    Ok(())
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
    sight: &crate::sight::Sight,
    thread: u64,
    call: String,
    page: &PageRequest,
) -> Result<PageResponse<CarriedOp>, Error> {
    let seen = sight.of_conversation(thread);
    CARRIED
        .range_of(ctx, &(thread, call.clone()), page)?
        .try_map(|(_, row)| seen.carried(&call, row))
}
