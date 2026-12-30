//! What a program asks whoever fills the role: whether an account may write a key of its own, and whether
//! a read list keeps somebody from another program. Where nobody fills it, no list stands.
use abi::AccountNumber;
use program::{Error, QueryCtx};

use crate::{Kept, Need, Party, Reader, Resource, ancestors, ask};

fn is_filled(ctx: &QueryCtx) -> bool {
    ctx.env().roles.get(abi::role::ACCESS).is_some()
}

/// Why an account may not write a key of the asking program's own, or nothing where it may.
pub fn judge_own(
    ctx: &QueryCtx,
    account: AccountNumber,
    key: String,
    mut resource: impl FnMut(&str) -> Result<Resource, Error>,
) -> Result<Option<String>, Error> {
    if !is_filled(ctx) {
        return Ok(None);
    }
    let kept = ancestors(&key).map(|at| {
        let resource = resource(at)?;
        let key = at.to_owned();
        Ok(Kept { key, resource })
    });
    let kept = kept.collect::<Result<_, Error>>()?;
    ctx.ask_role(ask::JudgeOwn {
        actor: vec![Party::Account(account)],
        needs: vec![Need::write(key)],
        kept,
    })
}

/// Whether a read list keeps a reader from what a program answers. A node judges this itself for whoever
/// has an account, and on a network that answers its own alone lets everybody else ask what a program
/// answers anyone, lists or not, so whatever answers those asks here.
pub fn kept_from(ctx: &QueryCtx, reader: Reader, program: &str) -> Result<bool, Error> {
    if !is_filled(ctx) {
        return Ok(false);
    }
    for name in ctx.ask_role(ask::Readable { reader })?.unread {
        if ctx.same_program(&name, program)? {
            return Ok(true);
        }
    }
    Ok(false)
}
