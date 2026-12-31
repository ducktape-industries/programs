//! The key of a direct room of one person and one agent, which the program in the role `encryption` has that
//! person's own devices make. The person alone opens the room: the agent is named for no key, and hears
//! what is said there from an app of the person's.
use ::program::{Error, ExecCtx};
use conversations_contract::foreign::is_a_person;
use encryption_role::chain::{self, Encryption};
use encryption_role::{ROLE, Resource};

use crate::discussed::ROOM;
use crate::{AccountNumber, Chat};

impl Encryption for Chat {}

pub(crate) fn keyed(
    ctx: &ExecCtx,
    id: &str,
    (one, other): (AccountNumber, AccountNumber),
) -> Result<(), Error> {
    if ctx.env().roles.get(ROLE).is_none() {
        return Ok(());
    }
    let person = match (is_a_person(ctx, one)?, is_a_person(ctx, other)?) {
        (true, false) => one,
        (false, true) => other,
        (true, true) | (false, false) => return Ok(()),
    };
    let room = Resource::new(&ctx.env().program, ROOM, id);
    chain::bring_over(&Chat, ctx, &room, vec![person])
}
