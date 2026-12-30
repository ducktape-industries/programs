//! A reply the model is still writing ends at a whole tool call once a person's message waits behind
//! it: the turn keeps every whole block, and the conversation goes on with the message. One that only
//! another agent waits behind goes to its end. Whoever writes the reply asks here at each whole call
//! (`Asker`) and ends it itself, since it alone knows what it has begun: harness hears of a call once
//! it is whole, so an end of its own would take back words somebody already reads as they are written.
//! The same holds of a whole turn (whole_turns.rs). Whoever does one asks here where its agent could stop,
//! between two steps of its or as it begins to write its answer (`interrupts`), has it stop, and ends the
//! turn with what it used until then. It asks too once its agent has nothing left to say and calls of its
//! still run.
use ::program::{Error, QueryCtx};
use pending_trait::Delivery;

use crate::resume::Failure;
use crate::state::HELD;
use crate::{Body, Via};

pub(crate) const SAID: &str = "a person's message came while you were still writing, so harness ended this turn after its last whole call and asks you with that message now: whatever you had not yet called is not done";

pub(crate) fn had_enough(ctx: &QueryCtx, delivery: &Delivery) -> Result<bool, Error> {
    match crate::delivers_to(delivery) {
        Some(thread) if crate::whole_turns::asks(ctx, thread) => {
            crate::whole_turns::had_enough(ctx, thread)
        }
        Some(thread) => a_person_waits(ctx, thread),
        None => Ok(false),
    }
}

/// Whether a whole turn stops here, where nobody has read the answer it is about to write. One that has done
/// nothing yet stops only where the answer it begins is to answer the message too.
pub(crate) fn interrupts(
    ctx: &QueryCtx,
    delivery: &Delivery,
    has_worked: bool,
) -> Result<bool, Error> {
    let Some(thread) = crate::delivers_to(delivery) else {
        return Ok(false);
    };
    Ok(a_person_waits(ctx, thread)? && (has_worked || crate::light::answers_both(ctx, thread)?))
}

pub(crate) fn why_it_ended(ctx: &QueryCtx, thread: u64, failure: Failure) -> Result<String, Error> {
    let for_a_person = failure.withdrawn() && a_person_waits(ctx, thread)?;
    Ok(match for_a_person {
        true => SAID.to_owned(),
        false => failure.text,
    })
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
