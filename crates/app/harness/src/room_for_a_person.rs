//! A reply the model is still writing ends at its next whole tool call once a person's message waits
//! behind it: harness withdraws the model's call, the turn keeps every whole block, and the
//! conversation goes on with the message. One that only another agent waits behind goes to its end.
use ::program::{Ctx, Error, QueryCtx};

use crate::resume::Failure;
use crate::state::{HELD, LIVE, PARTIALS};
use crate::{Body, Flow, Via};

const SAID: &str = "a person's message came while you were still writing, so harness ended this turn after its last whole call and asks you with that message now: whatever you had not yet called is not done";

pub(crate) async fn made(ctx: &Ctx, thread: u64) -> Result<(), Error> {
    if !still_written_past_a_call(ctx, thread)? {
        return Ok(());
    }
    if a_person_waits(ctx, thread)? {
        let as_a_turn_asks = crate::turns::delivered(thread);
        let _the_reply_goes_on_when_refused = crate::resume::withdrawn(ctx, as_a_turn_asks).await;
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

fn still_written_past_a_call(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let partial = PARTIALS.get(ctx, &thread)?;
    let still_written =
        partial.is_some_and(|partial| partial.flow == Flow::Open && partial.stop.is_none());
    let called = !LIVE.scan(ctx, LIVE.prefix_of(&thread).limit(1))?.is_empty();
    Ok(still_written && called)
}

fn a_person_waits(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let held = crate::agents::thread(ctx, id)?.held;
    for index in 0..held {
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
