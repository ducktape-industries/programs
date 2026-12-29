//! What a program asks the ownership role about its own keys: what ownership records of a key (none
//! where no ownership program runs or the key has no record), to be told when one is handed over,
//! whether an account acts for a party, and every account that does; and the party there that the
//! owner a program's own row names is.
use std::collections::BTreeSet;

use crate::{Op, PageRequest, Party, Query, Record, Reply, acting_account};
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx, code, unexpected_reply,
};

pub fn owner_of(principal: &Principal, program: &str) -> Party {
    match principal {
        Principal::Account(number) => Party::Account(*number),
        Principal::Root => Party::Program(program.to_owned()),
    }
}

fn answered(ctx: &QueryCtx, asked: &Query) -> Result<Option<(ProgramId, Reply)>, Error> {
    let Some(guardian) = ctx.env().role(abi::role::OWNERSHIP).ok().cloned() else {
        return Ok(None);
    };
    match ctx.query::<Query, Reply>(&guardian, asked) {
        Err(unseated) if unseated.code == code::UNKNOWN_PROGRAM => Ok(None),
        reply => Ok(Some((guardian, reply?))),
    }
}

pub fn recorded(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Record>, Error> {
    let asked = Query::Record {
        program: ctx.env().program.clone(),
        key,
    };
    match answered(ctx, &asked)? {
        None => Ok(None),
        Some((_, Reply::Record(record))) => Ok(record),
        Some((guardian, other)) => Err(unexpected_reply(&guardian, "Record", &other)),
    }
}

pub fn recorded_owner(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Party>, Error> {
    Ok(recorded(ctx, key)?.map(|record| record.owner))
}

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

pub fn accounts_of(ctx: &QueryCtx, party: &Party) -> Result<BTreeSet<AccountNumber>, Error> {
    let Party::Group(group) = party else {
        return Ok(acting_account(ctx, party)?.into_iter().collect());
    };
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut accounts = BTreeSet::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let asked = Query::Members {
            group: *group,
            page,
        };
        let members = match ctx.query::<Query, Reply>(&guardian, &asked)? {
            Reply::Members(members) => members,
            other => return Err(unexpected_reply(&guardian, "Members", &other)),
        };
        accounts.extend(members.items);
        match members.next {
            Some(next) => after = Some(next),
            None => return Ok(accounts),
        }
    }
}
