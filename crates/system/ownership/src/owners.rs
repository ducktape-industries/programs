//! What a program asks the ownership role about its own keys: the party ownership records as a
//! key's owner (none where no ownership program runs or the key has no record), to be told when
//! one is handed over, and whether an account acts for a party.
use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, code, unexpected_reply};

use crate::{Op, Party, Query, Reply, acting_account};

fn answered(ctx: &QueryCtx, asked: &Query) -> Result<Option<(ProgramId, Reply)>, Error> {
    let Some(guardian) = ctx.env().role(abi::role::OWNERSHIP).ok().cloned() else {
        return Ok(None);
    };
    match ctx.query::<Query, Reply>(&guardian, asked) {
        Err(unseated) if unseated.code == code::UNKNOWN_PROGRAM => Ok(None),
        reply => Ok(Some((guardian, reply?))),
    }
}

pub fn recorded_owner(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Party>, Error> {
    let asked = Query::Record {
        program: ctx.env().program.clone(),
        key,
    };
    match answered(ctx, &asked)? {
        None => Ok(None),
        Some((_, Reply::Record(record))) => Ok(record.map(|record| record.owner)),
        Some((guardian, other)) => Err(unexpected_reply(&guardian, "Record", &other)),
    }
}

// Has ownership tell this program of each of its keys handed over (`Op::Watch`), where an
// ownership program runs and does not already. Whether it begins only now: it told of no hand-over
// made before, so an owner the program keeps from then is to be read again.
pub fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<bool, Error> {
    let asked = Query::Watching {
        program: ctx.env().program.clone(),
    };
    match answered(ctx, &asked)? {
        None => Ok(false),
        Some((_, Reply::Watching(Some(kept)))) if kept == deliver => Ok(false),
        Some((guardian, Reply::Watching(_))) => {
            ctx.emit(guardian, &Op::Watch { deliver }, ::program::Reply::None);
            Ok(true)
        }
        Some((guardian, other)) => Err(unexpected_reply(&guardian, "Watching", &other)),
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
