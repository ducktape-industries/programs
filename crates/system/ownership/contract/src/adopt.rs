//! One-time (J-011 ⑥): what a program sends the ownership role to record owners for the owned rows
//! it kept before the role was seated, each linked to the policy that matches what the access
//! program enforces for it today. Goes once duckpond has run every program's `AdoptOwners`.
use crate::{Adopted, Op, Party, Rule, Writers};
use ::program::{Error, ExecCtx, Principal, QueryCtx, Reply, Resource};
use access_contract::{Ownership as Listing, Writers as Today, list_on, writers};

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
    let access = ctx.env().role(abi::role::ACCESS)?.clone();
    writers(key, |at| list_on(ctx, &access, program, at), resource)
}

pub fn adopt(ctx: &ExecCtx, items: Vec<Adopted>) -> Result<(), Error> {
    if items.is_empty() {
        return Ok(());
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, &Op::Adopt { items }, Reply::None);
    Ok(())
}
