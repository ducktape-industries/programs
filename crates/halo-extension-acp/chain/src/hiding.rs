//! Whether what an agent reads, types and thinks stays on the computer it runs on, as whoever manages it
//! chose. It stands by the agent alone, whatever computer or product it runs by, and stays with one that is
//! handed on. Nothing here takes anything out of what lands, since that would be on the chain by then: the
//! computer reads the row and says less (`said` in the placed code).
use ::program::{Error, ExecCtx, QueryCtx};
use store::Set;

use crate::{AccountNumber, commands};

pub const HIDDEN: Set<AccountNumber> = Set::new("hidden/");

pub(crate) fn hide(ctx: &ExecCtx, agent: AccountNumber, hidden: bool) -> Result<(), Error> {
    commands::its_manager(ctx, agent, "says what shows of its steps")?;
    match hidden {
        true => HIDDEN.insert(ctx, &agent),
        false => HIDDEN.remove(ctx, &agent),
    }
    Ok(())
}

pub(crate) fn hides(ctx: &QueryCtx, agent: AccountNumber) -> bool {
    HIDDEN.has(ctx, &agent)
}
