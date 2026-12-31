//! What a private event's words are encrypted under: the key of the thing `event <n>` at the role
//! `encryption`, which the devices of those in the event make and hand on.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use encryption_role::chain::{self, Encryption};
use encryption_role::{Resource, Sealed, in_thing};

use crate::program::Calendar;
use crate::{EVENT, EventId, WORDS};

impl Encryption for Calendar {}

fn thing(ctx: &QueryCtx, event: EventId) -> Resource {
    Resource::new(&ctx.env().program, EVENT, &event.to_string())
}

pub(crate) fn made(ctx: &ExecCtx, event: EventId, people: Vec<AccountNumber>) -> Result<(), Error> {
    Calendar.create_key(ctx, &thing(ctx, event), people)
}

/// Who opens it from now on.
pub(crate) fn opened_by(
    ctx: &ExecCtx,
    event: EventId,
    people: Vec<AccountNumber>,
) -> Result<(), Error> {
    chain::bring_over(&Calendar, ctx, &thing(ctx, event), people)
}

/// Refuses what is encrypted under another key than the one its people open it by now.
pub(crate) fn check(ctx: &QueryCtx, event: EventId, words: &Sealed) -> Result<(), Error> {
    chain::check(ctx, &in_thing(&thing(ctx, event), WORDS), words)
}
