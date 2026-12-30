//! Who writes an item, as a person picked them whole or let some in and took some off, as one step of the
//! caller's bulk, and the access role's own list beside it where a program fills that role.
use ::program::{Ownership as List, Party as Listed};
use access_role::Letting as Listing;
use ownership_role::{Letting, Party, Writers};
use view::host::{Error, Host};
use view::methods::{BulkStep, Call};

use crate::Item;

/// Who comes and who goes between the list a form opened with and the one it holds.
pub fn between(was: &[Party], now: &[Party]) -> Letting {
    let without = |some: &[Party], other: &[Party]| {
        let only = some.iter().filter(|party| !other.contains(party));
        only.cloned().collect()
    };
    Letting::Amended {
        add: without(now, was),
        remove: without(was, now),
    }
}

/// An op of the caller's own program as a step.
pub fn step<P: ::program::Interface>(op: &P::Op) -> BulkStep {
    Call::op::<P>(P::NAME, op).into()
}

pub async fn let_write(host: &Host, item: Item, to: Letting) -> Result<BulkStep, Error> {
    let let_write = ownership_role::act::LetWrite {
        name: item.label.kept(),
        program: item.program,
        key: item.key,
        to,
        like: None,
    };
    host.step(let_write).await
}

/// The same of the access role's own list, none while no program fills that role.
pub async fn access_step(
    host: &Host,
    program: &str,
    key: &str,
    to: &Letting,
) -> Result<Option<BulkStep>, Error> {
    if host.seated(abi::role::ACCESS).await?.is_none() {
        return Ok(None);
    }
    let to = match to {
        Letting::Whole(write) => Listing::Whole(Some(list(write)?)),
        Letting::Amended { add, remove } => Listing::Amended {
            add: access_parties(add)?,
            remove: remove.iter().filter_map(listed).collect(),
        },
    };
    let set = access_role::act::SetList {
        program: program.to_owned(),
        key: key.to_owned(),
        to,
    };
    host.step(set).await.map(Some)
}

pub async fn access_writers(
    host: &Host,
    program: &str,
    key: &str,
) -> Result<Option<Writers>, Error> {
    if host.seated(abi::role::ACCESS).await?.is_none() {
        return Ok(None);
    }
    let asked = access_role::ask::Writers {
        program: program.to_owned(),
        key: key.to_owned(),
    };
    Ok(Some(match host.query(asked).await? {
        access_role::Writers::Anyone => Writers::Anyone,
        access_role::Writers::Listed { list, .. } => writers(&list),
    }))
}

pub fn narrower(one: Writers, other: Writers) -> Writers {
    match (one, other) {
        (Writers::Anyone, write) | (write, Writers::Anyone) => write,
        (Writers::Owner, _) | (_, Writers::Owner) => Writers::Owner,
        (Writers::Listed(one), Writers::Listed(other)) => {
            let both: Vec<Party> = one
                .into_iter()
                .filter(|party| other.contains(party))
                .collect();
            match both.is_empty() {
                true => Writers::Owner,
                false => Writers::Listed(both),
            }
        }
    }
}

fn list(write: &Writers) -> Result<List, Error> {
    Ok(match write {
        Writers::Anyone => List::Anyone,
        Writers::Owner => List::Owner,
        Writers::Listed(parties) => List::Listed(access_parties(parties)?),
    })
}

// The parties as access's lists name them, which know no group and no vote.
fn access_parties(parties: &[Party]) -> Result<Vec<Listed>, Error> {
    let listed: Option<Vec<Listed>> = parties.iter().map(listed).collect();
    listed.ok_or_else(|| {
        Error::new(
            ::program::code::INVALID_INPUT,
            say!(access_roles_lists_name_no),
        )
    })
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
