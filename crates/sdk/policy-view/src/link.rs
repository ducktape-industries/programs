//! Who writes an item, set to what a person picked (one of its owner's live policies that says
//! exactly that, else a new one named as the item) or changed by who comes and goes, as steps of one
//! `op.bulk`; and access's own list beside it while the roster binds the access role.
use ::program::{Ownership as List, Party as Listed};
use ownership_contract::{Contract as Ownership, Party, PolicyId, Writers};
use view::host::Error;
use view::methods::{BulkStep, Bulked, bulk_fill, encode};
use view::prelude::*;

use crate::{Holdings, Item, holdings};

pub fn same(holdings: &Holdings, write: &Writers) -> Option<PolicyId> {
    holdings
        .live()
        .find(|policy| policy.write.lets_the_same(write) && policy.switched_to.is_none())
        .map(|policy| policy.id)
}

/// Who comes to write an item and who no longer does, for a change of its list as it stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub come: Vec<Listed>,
    pub gone: Vec<Listed>,
}

impl Change {
    pub fn between(was: &[Listed], now: &[Listed]) -> Change {
        let without = |some: &[Listed], other: &[Listed]| {
            let only = some.iter().filter(|party| !other.contains(party));
            only.cloned().collect()
        };
        Change {
            come: without(now, was),
            gone: without(was, now),
        }
    }
}

pub fn landed(answer: &Bulked) -> bool {
    matches!(answer, Bulked::Applied { .. })
}

pub fn step<P: ::program::Interface>(op: &P::Op) -> BulkStep {
    BulkStep {
        target: P::NAME.to_owned(),
        body: encode(op),
        fills: Vec::new(),
    }
}

pub async fn link(
    host: &Host,
    item: Item,
    owner: Party,
    write: Writers,
    first: u32,
) -> Result<Vec<BulkStep>, Error> {
    let held = holdings(host.clone(), owner).await?;
    let relink = |policy: PolicyId| ownership_contract::Op::Relink {
        program: item.program.clone(),
        key: item.key.clone(),
        policy,
    };
    if let Some(policy) = same(&held, &write) {
        return Ok(vec![step::<Ownership>(&relink(policy))]);
    }
    let create = ownership_contract::Op::Create {
        name: item.label.clone(),
        write,
    };
    let fill = bulk_fill(first, &encode(&relink(0)), &encode(&relink(PolicyId::MAX)))
        .map_err(|why| view::host::malformed(format!("a Relink has no policy slot: {why}")))?;
    let mut relinked = step::<Ownership>(&relink(0));
    relinked.fills.push(fill);
    Ok(vec![step::<Ownership>(&create), relinked])
}

/// What a person did to who writes an item: picked them whole, which takes the place of whoever is
/// listed, or let parties in and took them off, which leaves the others as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Pick(Writers),
    Change(Change),
}

impl Act {
    /// The steps that have it so for `item`, whose first runs as step `first` of the caller's bulk.
    pub async fn steps(
        self,
        host: &Host,
        item: Item,
        owner: Party,
        first: u32,
    ) -> Result<Vec<BulkStep>, Error> {
        match self {
            Act::Pick(write) => link(host, item, owner, write, first).await,
            Act::Change(change) => Ok(vec![amended(host, item, owner, &change).await?]),
        }
    }

    /// The same of access's own list, while the roster binds the access role.
    pub async fn access_step(
        &self,
        host: &Host,
        program: &str,
        key: &str,
    ) -> Result<Option<BulkStep>, Error> {
        match self {
            Act::Pick(write) => access_step(host, program, key, write).await,
            Act::Change(change) => access_amended(host, program, key, change).await,
        }
    }
}

// The step names the owner's policy that says so already, as it reads now, so no second one like it
// is made.
async fn amended(
    host: &Host,
    item: Item,
    owner: Party,
    change: &Change,
) -> Result<BulkStep, Error> {
    let governs = host.query(ownership_contract::ask::Effective {
        program: item.program.clone(),
        key: item.key.clone(),
    });
    let governs = governs.await?;
    let held = holdings(host.clone(), owner).await?;
    let parties = |listed: &[Listed]| -> Vec<Party> { listed.iter().map(party).collect() };
    let (add, remove) = (parties(&change.come), parties(&change.gone));
    let write = governs.map(|policy| policy.write.amended_for_item(&add, &remove));
    let amend = ownership_contract::Op::AmendItem {
        program: item.program,
        key: item.key,
        name: item.label,
        add,
        remove,
        like: write.and_then(|write| same(&held, &write)),
    };
    Ok(step::<Ownership>(&amend))
}

async fn access_amended(
    host: &Host,
    program: &str,
    key: &str,
    change: &Change,
) -> Result<Option<BulkStep>, Error> {
    if !access_gates(host).await? {
        return Ok(None);
    }
    let amend = access_contract::Op::Amend {
        program: program.to_owned(),
        key: key.to_owned(),
        add: change.come.clone(),
        remove: change.gone.clone(),
    };
    Ok(Some(step::<access_contract::Contract>(&amend)))
}

pub async fn access_gates(host: &Host) -> Result<bool, Error> {
    let roles = host.query(programs_contract::ask::Roles).await?;
    Ok(::program::access_checker(&roles).is_some())
}

pub async fn access_step(
    host: &Host,
    program: &str,
    key: &str,
    write: &Writers,
) -> Result<Option<BulkStep>, Error> {
    if !access_gates(host).await? {
        return Ok(None);
    }
    if lists_a_group_or_the_vote(write) {
        return Err(Error::new(
            ::program::code::INVALID_INPUT,
            "the access role's lists name no group and no vote, so these writers can't be set there too",
        ));
    }
    let set = access_contract::Op::Set {
        program: program.to_owned(),
        key: key.to_owned(),
        list: Some(list(write)),
    };
    Ok(Some(step::<access_contract::Contract>(&set)))
}

pub async fn access_writers(host: &Host, program: &str, key: &str) -> Result<Option<List>, Error> {
    if !access_gates(host).await? {
        return Ok(None);
    }
    let asked = access_contract::ask::Writers {
        program: program.to_owned(),
        key: key.to_owned(),
    };
    Ok(Some(match host.query(asked).await? {
        access_contract::Writers::Anyone => List::Anyone,
        access_contract::Writers::Listed { list, .. } => list,
    }))
}

pub fn narrower(one: List, other: List) -> List {
    match (one, other) {
        (List::Anyone, list) | (list, List::Anyone) => list,
        (List::Owner, _) | (_, List::Owner) => List::Owner,
        (List::Listed(one), List::Listed(other)) => {
            let both: Vec<Listed> = one
                .into_iter()
                .filter(|party| other.contains(party))
                .collect();
            match both.is_empty() {
                true => List::Owner,
                false => List::Listed(both),
            }
        }
    }
}

fn lists_a_group_or_the_vote(write: &Writers) -> bool {
    match write {
        Writers::Listed(parties) => parties
            .iter()
            .any(|party| matches!(party, Party::Group(_) | Party::Vote)),
        Writers::Anyone | Writers::Owner => false,
    }
}

pub fn list(write: &Writers) -> List {
    match write {
        Writers::Anyone => List::Anyone,
        Writers::Owner => List::Owner,
        Writers::Listed(parties) => List::Listed(parties.iter().filter_map(listed).collect()),
    }
}

pub fn writers(list: &List) -> Writers {
    match list {
        List::Anyone => Writers::Anyone,
        List::Owner => Writers::Owner,
        List::Listed(parties) => Writers::Listed(parties.iter().map(party).collect()),
    }
}

pub fn listed(party: &Party) -> Option<Listed> {
    match party {
        Party::Account(number) => Some(Listed::Account(*number)),
        Party::Program(program) => Some(Listed::Program(program.clone())),
        Party::Group(_) | Party::Vote => None,
    }
}

pub fn party(listed: &Listed) -> Party {
    match listed {
        Listed::Account(number) => Party::Account(*number),
        Listed::Program(program) => Party::Program(program.clone()),
    }
}
