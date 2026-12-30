//! A reply the model is still writing ends at a whole tool call once a person's message waits behind
//! it: the turn keeps every whole block, and the conversation goes on with the message. One that only
//! another agent waits behind goes to its end. Whoever writes the reply asks here at each whole call
//! (`Asker`) and ends it itself, since it alone knows what it has begun: harness hears of a call once
//! it is whole, so an end of its own would take back words somebody already reads as they are written.
//! A whole turn (whole_turns.rs) comes in pieces, and harness withdraws it itself between two steps of
//! its, or as it begins to write its answer: as with any reply, before anybody read a word of what is
//! let go. Whoever does one asks here once its agent has nothing left to say and calls of its still run.
use ::program::{Ctx, Error, QueryCtx};
use pending_trait::Delivery;

use crate::resume::Failure;
use crate::state::{HELD, PARTIALS};
use crate::{Body, Flow, Via};

const SAID: &str = "a person's message came while you were still writing, so harness ended this turn after its last whole call and asks you with that message now: whatever you had not yet called is not done";

pub(crate) fn had_enough(ctx: &QueryCtx, delivery: &Delivery) -> Result<bool, Error> {
    match crate::delivers_to(delivery) {
        Some(thread) if crate::whole_turns::asks(ctx, thread) => {
            crate::whole_turns::had_enough(ctx, thread)
        }
        Some(thread) => a_person_waits(ctx, thread),
        None => Ok(false),
    }
}

pub(crate) async fn stepped(ctx: &Ctx, thread: u64) -> Result<(), Error> {
    if a_person_waits(ctx, thread)? && may_end_here(ctx, thread)? {
        let as_a_turn_asks = crate::turns::delivered(thread);
        let _the_reply_goes_on_when_refused =
            crate::resume::withdrawn(ctx, thread, as_a_turn_asks).await;
    }
    Ok(())
}

pub(crate) fn why_it_ended(ctx: &QueryCtx, thread: u64, failure: Failure) -> Result<String, Error> {
    let for_a_person = failure.withdrawn() && a_person_waits(ctx, thread)?;
    Ok(match for_a_person {
        true => SAID.to_owned(),
        false => failure.text,
    })
}

fn may_end_here(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let Some(partial) = PARTIALS.get(ctx, &thread)? else {
        return Ok(false);
    };
    let still_written = partial.flow == Flow::Open && partial.stop.is_none();
    Ok(still_written && crate::whole_turns::may_end(ctx, thread)?)
}

fn a_person_waits(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    for index in crate::turns::held(ctx, &crate::agents::thread(ctx, id)?)? {
        let Some(Body::Heard { items }) = HELD.get(ctx, &(id, index))? else {
            continue;
        };
        for item in items {
            let is_owed = matches!(item.via, Via::Owed { .. });
            let Some(author) = item.envelope.author.account().filter(|_| is_owed) else {
                continue;
            };
            if crate::posted::is_person(ctx, author)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
