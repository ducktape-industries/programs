//! Who writes an item, set to what a person picked: one of its owner's live policies that says
//! exactly that, else a new one named as the item, then a Relink, as steps of one `op.bulk`; and
//! access's own list beside it while the roster binds the access role: who writes is the narrower.
use ::program::{Ownership as List, Party as Listed};
use ownership_contract::{Contract as Ownership, Party, PolicyId, Writers};
use view::host::Error;
use view::methods::{BulkStep, Bulked, bulk_fill, encode};
use view::prelude::*;

use crate::{Holdings, Item, holdings};

pub fn same(holdings: &Holdings, write: &Writers) -> Option<PolicyId> {
    holdings
        .live()
        .find(|policy| policy.write == *write && policy.switched_to.is_none())
        .map(|policy| policy.id)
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
