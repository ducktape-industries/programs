//! What a program asks the ownership role about a key of its own: the party ownership records as
//! its owner (none where no ownership program runs or the key has no record), and whether an
//! account acts for a party.
use ::program::{AccountNumber, Error, QueryCtx, code, unexpected_reply};

use crate::{Party, Query, Reply, acting_account};

pub fn recorded_owner(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Party>, Error> {
    let Some(guardian) = ctx.env().role(abi::role::OWNERSHIP).ok().cloned() else {
        return Ok(None);
    };
    let asked = Query::Record {
        program: ctx.env().program.clone(),
        key,
    };
    let reply = match ctx.query::<Query, Reply>(&guardian, &asked) {
        Err(unseated) if unseated.code == code::UNKNOWN_PROGRAM => return Ok(None),
        reply => reply?,
    };
    match reply {
        Reply::Record(record) => Ok(record.map(|record| record.owner)),
        other => Err(unexpected_reply(&guardian, "Record", &other)),
    }
}

pub fn acts_for(ctx: &QueryCtx, party: &Party, account: AccountNumber) -> Result<bool, Error> {
    let Party::Group(group) = party else {
        return Ok(acting_account(ctx, party)? == Some(account));
    };
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = Query::InGroup {
        group: *group,
        account,
    };
    match ctx.query::<Query, Reply>(&guardian, &asked)? {
        Reply::InGroup(listed) => Ok(listed),
        other => Err(unexpected_reply(&guardian, "InGroup", &other)),
    }
}
