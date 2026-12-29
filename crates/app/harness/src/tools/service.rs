//! An HTTP service called as the agent: the write that asks it and waits for its whole answer, and
//! the code a refusal is read as from its status.
use ::program::within::{Sealed, filler};
use ::program::{Error, ExecCtx, code};
use pending_trait::Delivery;

use super::Write;
use crate::state::Requested;

pub(crate) fn whole(ctx: &ExecCtx, request: Requested) -> Result<Vec<Write>, Error> {
    let asked = egress_trait::Op::Request(request.delivered(Delivery::Whole));
    Ok(vec![Write {
        target: filler::<egress_trait::Op>(ctx)?,
        payload: Sealed::of::<egress_trait::Op>(&asked).bytes(),
        rollback: false,
    }])
}

pub(crate) fn refused_as(status: u16) -> &'static str {
    match status {
        400 | 422 => code::INVALID_INPUT,
        403 => code::UNAUTHORIZED,
        404 => code::NOT_FOUND,
        503 => code::UNSUPPORTED,
        _ => code::WRONG_STATE,
    }
}
