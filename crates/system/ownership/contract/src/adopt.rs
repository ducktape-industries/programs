//! One-time (J-011 ⑥): what a program sends the ownership role to record owners for the owned rows
//! it kept before the role was seated, each linked to the policy that matches what the access
//! program enforces for it today. Goes once duckpond has run every program's `AdoptOwners`.
use crate::{Adopted, Op, Party, Rule, Writers};
use ::program::{Error, ExecCtx, Principal, QueryCtx, Reply, Resource, unexpected_reply};
use access_contract::{Ownership as Listing, Writers as Today, writers};

pub fn owner_of(principal: &Principal, program: &str) -> Party {
    match principal {
        Principal::Account(number) => Party::Account(*number),
        Principal::Root => Party::Program(program.to_owned()),
    }
}

pub fn rule_of(owner: &Party, today: &Today) -> Rule {
    let Today::Listed {
        at,
        owner: set_by,
        list,
    } = today
    else {
        return Rule::Open;
    };
    let mut parties: Vec<Party> = match list {
        Listing::Anyone => return Rule::Open,
        Listing::Owner => Vec::new(),
        Listing::Listed(parties) => parties.iter().cloned().map(Party::from).collect(),
    };
    let by = set_by.clone().map_or_else(|| owner.clone(), Party::from);
    if by != *owner && !parties.contains(&by) {
        parties.push(by.clone());
    }
    if parties.is_empty() {
        return Rule::OwnerOnly;
    }
    Rule::List {
        at: at.clone(),
        write: Writers::Listed(parties),
        by,
    }
}

pub fn writers_of(
    ctx: &QueryCtx,
    program: &str,
    key: &str,
    resource: impl FnMut(&str) -> Result<Resource, Error>,
) -> Result<Today, Error> {
    let checker = ctx.env().role(abi::role::ACCESS)?.clone();
    let list = |at: &str| -> Result<Option<Listing>, Error> {
        let asked = access_contract::Query::List {
            program: program.to_owned(),
            key: at.to_owned(),
        };
        match ctx.query::<access_contract::Query, access_contract::Reply>(&checker, &asked)? {
            access_contract::Reply::List(list) => Ok(list),
            other => Err(unexpected_reply(&checker, "List", &other)),
        }
    };
    writers(key, list, resource)
}

pub fn adopt(ctx: &ExecCtx, items: Vec<Adopted>) -> Result<(), Error> {
    if items.is_empty() {
        return Ok(());
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, &Op::Adopt { items }, Reply::None);
    Ok(())
}
