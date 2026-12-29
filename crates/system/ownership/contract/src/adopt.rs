//! What a program sends the ownership role to record owners for owned rows no claim recorded.
use crate::{Adopted, Op};
use ::program::{Error, ExecCtx, Reply};

pub fn adopt(ctx: &ExecCtx, items: Vec<Adopted>) -> Result<(), Error> {
    if items.is_empty() {
        return Ok(());
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, &Op::Adopt { items }, Reply::None);
    Ok(())
}
