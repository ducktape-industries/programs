//! What the agent looks up in a talk. The computer that answers has what is asked among the talk's words,
//! asks harness as its own query (`found`), which stands on no block, and encrypts what is answered:
//! neither is anybody else's to read, and no app of the person's has a hand in it, so that what the agent
//! finds is what the network holds.
use ::program::{Ctx, Error, QueryCtx, invalid, not_found, unauthorized, wrong_state};
use sealed_asks_trait::{LookedUp, Lookup, LookupSaid, LookupStep, Op};
use sealed_words::is_sealed;
use serde_json::Value;

use crate::agents::{agent_named, thread};
use crate::calls::{in_its_turn, invalid_json, no_tool, refusal};
use crate::let_go::{self, CALL_ASKS, OWN, Waiter};
use crate::state::CALLS;
use crate::tools::{self, Resolved, Seat, Step};
use crate::{CallRow, model_program};

fn row_of(ctx: &QueryCtx, id: u64, call: &str) -> Result<CallRow, Error> {
    let row = CALLS.get(ctx, &(id, call.to_owned()))?;
    row.ok_or_else(|| not_found(format!("conversation {id} has no call {call}")))
}

/// Whether `call` was looked up, as its input in its turn tells for good: a tool may come to do more
/// than read, or to be gone, by the time what it once found is told again. An act that came encrypted
/// never ran.
pub(super) fn was_looked_up(ctx: &QueryCtx, id: u64, call: &str) -> Result<bool, Error> {
    let input = in_its_turn(ctx, id, call)?;
    Ok(input.is_some_and(|input| is_sealed(&input)))
}

/// Has the computer that answers the talk look `call` up. A run of the same call that a change of code
/// cut off may still be asking: it is withdrawn first.
pub(crate) async fn look_up(ctx: &Ctx, id: u64, call: &str) -> Result<LookedUp, Error> {
    let_go::asks_of(ctx, id, call).await?;
    let row = thread(ctx, id)?;
    let agent = agent_named(ctx, row.agent)?;
    let provider = super::provider_of(ctx, &agent, Some(id))?;
    let provider = provider.ok_or_else(|| wrong_state(super::TOLD_BY_NOBODY))?;
    let own = super::own_as(ctx, &row, call)?;
    let own = own.ok_or_else(|| wrong_state(format!("conversation {id} is not encrypted")))?;
    let program = model_program::of(ctx, &provider)?;
    let ask = Op::LookUpOwn {
        provider,
        lookup: Lookup {
            asks: crate::looks_as(id, call),
            input: row_of(ctx, id, call)?.input,
        },
        own,
        delivery: let_go::drawing(id, call),
    };
    let waiter = Waiter::call(id, call, OWN);
    let_go::asks(ctx, &waiter, &program);
    let answered = model_program::sent(ctx, row.agent, program, &ask).await;
    let_go::asks_no_more(ctx, &waiter);
    if answered.is_err() {
        super::news::came_to_nothing(ctx, &row)?;
    }
    abi::decode(&answered?).map_err(::program::kernel::error_from)
}

/// Refuses any but the computer the look-up is with: what it finds is read by the agent's rights.
fn asked_by_its_computer(ctx: &QueryCtx, id: u64, call: &str) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let program = CALL_ASKS.get(ctx, &(id, call.to_owned(), OWN))?;
    let answers = match program {
        Some(program) => sealed_asks_trait::answered_at(ctx, program, let_go::drawing(id, call))?,
        None => None,
    };
    match answers == Some(node) {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "call {call} of conversation {id} is looked up by the computer that answers it alone"
        ))),
    }
}

/// What `call` finds with `input`, for the computer it is asked of, a step at a time where it takes
/// more than one read. Why it finds nothing is told as what it found: it repeats what was asked, and both
/// are encrypted.
pub(crate) fn found(
    ctx: &QueryCtx,
    id: u64,
    call: &str,
    input: &str,
    step: LookupStep,
) -> Result<LookupSaid, Error> {
    asked_by_its_computer(ctx, id, call)?;
    let seat = Seat {
        thread: id,
        agent: thread(ctx, id)?.agent,
        call,
    };
    let asked = asked(ctx, &seat, input);
    if let LookupStep::Reads(read) = &step {
        let (tool, input) = asked?;
        let steps = tool.steps();
        let steps = steps.ok_or_else(|| invalid("what is looked up here takes one read"))?;
        return (steps.reads)(ctx, &seat, input, read).map(LookupSaid::Read);
    }
    let found = asked.and_then(|(tool, input)| match (tool.steps(), step) {
        (Some(steps), LookupStep::GoesOn { so_far, read }) => (steps.goes_on)(&so_far, read),
        (Some(steps), _) => (steps.begins)(ctx, &seat, input),
        (None, _) => tool.looked_up(ctx, &seat, input).map(Step::Done),
    });
    Ok(match found {
        Ok(Step::Done(value)) => LookupSaid::Found {
            text: value.to_string(),
            failed: false,
        },
        Ok(Step::Reads { reads, so_far }) => LookupSaid::Reads { reads, so_far },
        Err(error) => LookupSaid::Found {
            text: refusal(&error),
            failed: true,
        },
    })
}

fn asked(ctx: &QueryCtx, seat: &Seat, input: &str) -> Result<(Resolved, Value), Error> {
    let name = row_of(ctx, seat.thread, seat.call)?.tool;
    let input = tools::undetached(input);
    let read = serde_json::from_str::<Value>(&input);
    let mut input = read.map_err(|_| invalid(invalid_json(&input)))?;
    tools::untyped_read(&name, &mut input);
    let tool = tools::resolve(ctx, seat.agent, &name).map_err(invalid)?;
    let tool = tool.ok_or_else(|| invalid(no_tool(&name)))?;
    tool.check(&input).map_err(invalid)?;
    Ok((tool, input))
}
