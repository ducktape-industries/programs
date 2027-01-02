//! What is kept: whose each item is and the rule it links to, where the kernel looks for it, every rule
//! ever said in one list, and the accounts that own the network.
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use ownership_role::{Party, PolicyId, Writers};
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx};
use store::{Item, Map};

/// The program that keeps an item, and its key there.
pub(crate) type At = (ProgramId, Vec<u8>);

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Deed {
    pub owner: Party,
    pub rule: PolicyId,
}

/// Who may write whatever links to it, beside the item's own owner. Its number is its place in the list.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Said {
    pub owner: Party,
    pub name: String,
    pub write: Writers,
}

pub(crate) const DEEDS: Map<At, Deed> = Map::new("record/");

const SAID: Item<Vec<Said>> = Item::new("said");

pub(crate) const OWNERS: Item<Vec<AccountNumber>> = Item::new("owners");

pub(crate) const TABLES: &[Table] = &[DEEDS.table(), SAID.table(), OWNERS.table()];

/// Every rule, each by its number.
pub(crate) fn every(ctx: &QueryCtx) -> Result<Vec<(PolicyId, Said)>, Error> {
    Ok((1..).zip(SAID.get(ctx)?.unwrap_or_default()).collect())
}

pub(crate) fn rule(ctx: &QueryCtx, number: PolicyId) -> Result<Option<Said>, Error> {
    let mut all = every(ctx)?.into_iter();
    let found = all.find(|(at, _)| *at == number);
    Ok(found.map(|(_, said)| said))
}

/// The rule by which `owner` lets just those of `write` in, said now if it never was.
pub(crate) fn said_as(
    ctx: &ExecCtx,
    owner: &Party,
    name: &str,
    write: Writers,
) -> Result<PolicyId, Error> {
    let all = every(ctx)?;
    let is_it = |said: &Said| (said.owner == *owner) & said.write.lets_the_same(&write);
    if let Some((number, _)) = all.iter().find(|(_, said)| is_it(said)) {
        return Ok(*number);
    }
    let number = all.len() as PolicyId + 1;
    let another = Said {
        owner: owner.clone(),
        name: name.to_owned(),
        write,
    };
    let rules = all.into_iter().map(|(_, said)| said);
    SAID.put(ctx, &rules.chain([another]).collect());
    Ok(number)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let now = |party: Party| match party {
        Party::Program(program) if program == from => Party::Program(to.to_owned()),
        party => party,
    };
    for ((program, key), deed) in DEEDS.all(ctx)? {
        let owner = now(deed.owner);
        let deed = Deed { owner, ..deed };
        if program == from {
            DEEDS.remove(ctx, &(program, key.clone()));
            DEEDS.put(ctx, &(to.to_owned(), key), &deed);
        } else {
            DEEDS.put(ctx, &(program, key), &deed);
        }
    }
    let rules = every(ctx)?.into_iter().map(|(_, said)| Said {
        owner: now(said.owner),
        write: match said.write {
            Writers::Listed(parties) => Writers::Listed(parties.into_iter().map(now).collect()),
            write => write,
        },
        ..said
    });
    SAID.put(ctx, &rules.collect());
    Ok(())
}
