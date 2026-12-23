//! An egress service called as the agent: the write that asks it and waits for its whole answer,
//! and the code a refusal is read as from its status.
use ::program::{Error, ExecCtx, code};
use egress_contract as egress;

use super::Write;

pub(crate) fn whole(ctx: &ExecCtx, request: egress::Request) -> Result<Vec<Write>, Error> {
    let target = ctx.env().role(abi::role::EGRESS)?.clone();
    let op = egress::Op::Request {
        request,
        delivery: egress::Delivery::Whole,
        wait: None,
    };
    let payload = abi::encode(&op);
    Ok(vec![Write {
        target,
        payload,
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
