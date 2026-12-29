//! What the network lets one run spend, as the program in the validators' role answers it: a program
//! whose op grows with what it is given asks it, and says no in words where the run would only end.
use abi::role;
use program::{Error, QueryCtx, unexpected_reply};

use crate::{Limits, Query, Reply};

/// None where the network sets no limits.
pub fn limits(ctx: &QueryCtx) -> Result<Option<Limits>, Error> {
    let seat = &ctx.env().role(role::VALIDATORS)?.clone();
    match ctx.query(seat, &Query::Limits)? {
        Reply::Limits { now, .. } => Ok(now),
        other => Err(unexpected_reply(seat, "Limits", &other)),
    }
}
