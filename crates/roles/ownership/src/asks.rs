//! What a program asks whoever fills the role: whose a key of its own is, whether an account acts for a
//! party, every account that does, and who owns the network. Where nobody fills it no key is recorded
//! and no group owns the network.
use std::collections::BTreeSet;

use abi::AccountNumber;
use abi::open::Open;
use borsh::BorshDeserialize;
use identity_role::account_of;
use program::{Ask, Error, ExecCtx, Principal, QueryCtx, Reply as Wanted, code};
use store::PageRequest;

use crate::{
    Contract, GroupId, Grouped, Of, Op, Owned, Party, Recorded, WhichGroup, WhichMembers, ask,
};

/// The party that the owner a program's own row names is.
pub fn owner_of(principal: &Principal, program: &str) -> Party {
    match principal {
        Principal::Account(number) => Party::Account(*number),
        Principal::Root => Party::Program(program.to_owned()),
    }
}

fn where_filled<A: Ask<Program = Contract>>(
    ctx: &QueryCtx,
    ask: A,
) -> Result<Option<A::Reply>, Error> {
    if ctx.env().role(abi::role::OWNERSHIP).is_err() {
        return Ok(None);
    }
    match ctx.ask_role(ask) {
        Err(unseated) if unseated.code == code::UNKNOWN_PROGRAM => Ok(None),
        answer => answer.map(Some),
    }
}

/// What the role answered, refused where a newer program says it in a way this code can't read, which must
/// not pass for a thing nobody guards.
pub fn read<T: BorshDeserialize>(told: Open<T>) -> Result<T, Error> {
    told.read().ok_or_else(|| {
        let behind = "this program was built before a way of saying who may change something that the network's ownership program uses: bring this program up to date";
        Error::new(code::UNSUPPORTED, behind)
    })
}

/// Whose something is and who else may change it, or nothing where there is no record of it.
pub fn rule(ctx: &QueryCtx, of: Of) -> Result<Option<Owned>, Error> {
    let lets = Vec::new();
    ctx.ask_role(ask::Rule { of, lets })?.map(read).transpose()
}

/// Whether an account may write something: it owns it, or the policy that governs it lets it.
pub fn lets(ctx: &QueryCtx, of: Of, account: AccountNumber) -> Result<bool, Error> {
    let lets = vec![account];
    let owned = ctx.ask_role(ask::Rule { of, lets })?.map(read);
    Ok(owned
        .transpose()?
        .is_some_and(|owned| !owned.lets.is_empty()))
}

/// The same of a key of the asking program's own.
pub fn recorded(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Owned>, Error> {
    let program = ctx.env().program.clone();
    let of = Of::Item { program, key };
    let lets = Vec::new();
    let owned = where_filled(ctx, ask::Rule { of, lets })?.flatten();
    owned.map(read).transpose()
}

pub fn recorded_owner(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Party>, Error> {
    Ok(recorded(ctx, key)?.map(|owned| owned.owner))
}

/// The account that acts as a party by itself: none for a group or the vote.
pub fn acting_account(ctx: &QueryCtx, party: &Party) -> Result<Option<AccountNumber>, Error> {
    match party {
        Party::Account(number) => Ok(Some(*number)),
        Party::Program(program) => account_of(ctx, program),
        Party::Group(_) | Party::Vote => Ok(None),
    }
}

pub fn acts_for(ctx: &QueryCtx, party: &Party, account: AccountNumber) -> Result<bool, Error> {
    match *party {
        Party::Group(group) => {
            let these = WhichMembers::These(vec![account]);
            let grouped = grouped(ctx, WhichGroup::Number(group), these)?;
            Ok(grouped.is_some_and(|grouped| !grouped.members.items.is_empty()))
        }
        _ => Ok(acting_account(ctx, party)? == Some(account)),
    }
}

/// A group and those of its accounts that are asked for, or nothing where there is no such group.
pub fn grouped(
    ctx: &QueryCtx,
    of: WhichGroup,
    members: WhichMembers,
) -> Result<Option<Grouped>, Error> {
    let grouped = where_filled(ctx, ask::GroupWith { of, members })?.flatten();
    grouped.map(read).transpose()
}

/// Every account that acts for a party.
pub fn accounts_of(ctx: &QueryCtx, party: &Party) -> Result<BTreeSet<AccountNumber>, Error> {
    let Party::Group(group) = *party else {
        return Ok(acting_account(ctx, party)?.into_iter().collect());
    };
    let mut accounts = BTreeSet::new();
    let mut after = None;
    loop {
        let page = WhichMembers::All(PageRequest { after, limit: None });
        let Some(grouped) = grouped(ctx, WhichGroup::Number(group), page)? else {
            return Ok(accounts);
        };
        accounts.extend(grouped.members.items);
        match grouped.members.next {
            Some(next) => after = Some(next),
            None => return Ok(accounts),
        }
    }
}

/// The group whose members own this network.
pub fn network_owners(ctx: &QueryCtx) -> Result<Option<GroupId>, Error> {
    let nobody = WhichMembers::These(Vec::new());
    Ok(grouped(ctx, WhichGroup::Owners, nobody)?.map(|owners| owners.id))
}

pub fn network_owners_or(
    ctx: &QueryCtx,
    named_before: &store::Item<GroupId>,
) -> Result<Option<GroupId>, Error> {
    match network_owners(ctx)? {
        None => named_before.get(ctx),
        named => Ok(named),
    }
}

/// Whether an account is one of those who own this network.
pub fn operates(ctx: &QueryCtx, account: AccountNumber) -> Result<bool, Error> {
    let these = WhichMembers::These(vec![account]);
    let owners = grouped(ctx, WhichGroup::Owners, these)?;
    Ok(owners.is_some_and(|owners| !owners.members.items.is_empty()))
}

/// Says whose keys of the program's own are.
pub fn record(ctx: &ExecCtx, items: Vec<Recorded>) -> Result<(), Error> {
    if items.is_empty() {
        return Ok(());
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    ctx.emit(role, &Op::Record { items }, Wanted::None);
    Ok(())
}
