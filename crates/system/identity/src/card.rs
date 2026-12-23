//! An account of this network whose card, its name, picture or nature, came to say something else:
//! crosspond is told, which brings the new card to each linked network that has the one before.
use ::program::{ExecCtx, Reply};

use crate::{AccountNumber, Crossing};

pub(crate) fn changed(
    ctx: &ExecCtx,
    account: AccountNumber,
    before: Option<Crossing>,
    now: Option<Crossing>,
) {
    let Some(now) = now else {
        return;
    };
    let as_before = before.map(|before| Crossing {
        updated_at: now.updated_at,
        ..before
    });
    if as_before.as_ref() == Some(&now) {
        return;
    }
    let env = ctx.env();
    let Some(crosspond) = env.roles.get(abi::role::CROSSPOND) else {
        return;
    };
    let bring = crosspond_contract::Op::BringCard {
        account,
        after: None,
    };
    ctx.emit(crosspond.clone(), &bring, Reply::Wanted);
}
