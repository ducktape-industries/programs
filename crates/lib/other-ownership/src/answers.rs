//! What whoever asks the role is answered.
use abi::open::Open;
use ownership_role::{
    Grouped, Of, Owned, Party, Policy, PolicyId, Query, Reply, WhichGroup, WhichMembers,
};
use program::{AccountNumber, Error, QueryCtx, not_found};
use store::{PageRequest, PageRows};

use crate::deeds::{At, DEEDS, Said, every, rule};
use crate::rules::{THE_OWNERS, acts_for, is_let_in, owners};

/// What a key that is a text ends in, which a name of it leaves out.
const KEY_END: &[u8] = b"\0\0";

pub(crate) fn answer(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Policies { owner, page } => {
            let listing = page.listing(ctx, PageRequest::scope_of(&owner))?;
            let theirs = every(ctx)?
                .into_iter()
                .filter(|(_, said)| said.owner == owner);
            let policies: Vec<Policy> = theirs.map(policy).collect();
            Reply::Policies(listing.slice(&policies)?)
        }
        Query::GroupWith { of, members } => {
            Reply::GroupWith(grouped(ctx, of, members)?.as_ref().map(Open::of))
        }
        Query::Rule { of, lets } => Reply::Rule(owned(ctx, of, lets)?.as_ref().map(Open::of)),
    })
}

fn policy((id, said): (PolicyId, Said)) -> Policy {
    Policy {
        id,
        owner: said.owner,
        name: said.name,
        write: said.write,
        retired: false,
        switched_to: None,
    }
}

/// The one group there is, where it was founded with somebody.
fn grouped(ctx: &QueryCtx, of: WhichGroup, asked: WhichMembers) -> Result<Option<Grouped>, Error> {
    let id = match of {
        WhichGroup::Owners => THE_OWNERS,
        WhichGroup::Number(id) => id,
    };
    let owners = owners(ctx, id)?;
    if owners.is_empty() {
        return Ok(None);
    }
    let members = match asked {
        WhichMembers::All(page) => {
            let listing = page.listing(ctx, PageRequest::scope_of(&id))?;
            listing.slice(&owners)?.into()
        }
        WhichMembers::These(accounts) => {
            let theirs = accounts
                .into_iter()
                .filter(|account| owners.contains(account));
            PageRows {
                items: theirs.collect(),
                next: None,
            }
        }
    };
    Ok(Some(Grouped {
        id,
        name: "Owners".into(),
        manager: Party::Vote,
        members,
    }))
}

fn owned(ctx: &QueryCtx, of: Of, asked: Vec<AccountNumber>) -> Result<Option<Owned>, Error> {
    let (owner, policy) = match of {
        Of::Policy(number) => (None, number),
        Of::Item { program, key } => {
            let at = (program, key);
            match DEEDS.get(ctx, &at)? {
                Some(deed) => (Some(deed.owner), deed.rule),
                None => return none_at(ctx, &at),
            }
        }
    };
    let Some(said) = rule(ctx, policy)? else {
        return Ok(None);
    };
    let owner = owner.unwrap_or_else(|| said.owner.clone());
    let mut lets = Vec::new();
    for account in asked {
        let is_owner = acts_for(ctx, &owner, account)?;
        if is_owner | is_let_in(ctx, &said.write, account)? {
            lets.push(account);
        }
    }
    Ok(Some(Owned {
        owner,
        policy,
        policy_owner: said.owner,
        name: said.name,
        write: said.write,
        retired: false,
        revision: 0,
        lets,
    }))
}

/// Nothing is recorded at the key, unless it is what people call an item that is kept at a longer one.
fn none_at(ctx: &QueryCtx, (program, name): &At) -> Result<Option<Owned>, Error> {
    let ended = [name, KEY_END].concat();
    let after_a_table = [b"/", ended.as_slice()].concat();
    let is_called_so = |key: &Vec<u8>| (*key == ended) | key.ends_with(&after_a_table);
    let kept = DEEDS.scan(ctx, DEEDS.prefix_of(program))?;
    let mut keys = kept.into_iter().map(|((_, key), _)| key);
    match keys.find(is_called_so) {
        None => Ok(None),
        Some(whole) => Err(not_found(format!(
            "{program} keeps no item at that key: the item's whole key is {:?}",
            String::from_utf8_lossy(&whole)
        ))),
    }
}
