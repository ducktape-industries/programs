//! What an app's code asks of the nodes that run it beyond what the vote let it do there: the ops that
//! would let it, and what each lets, in words.
use program::requires::{Serves, StatedHalo};

use crate::{Capability, Grants, Op, asks_to};

/// The ops that let `program` do on nodes what its code states, over its row and its optional grants
/// as they stand; `None` where nothing told what the optional ones are.
pub fn lacking(
    program: &str,
    stated: StatedHalo,
    row: Option<Grants>,
    optional: Option<Vec<Capability>>,
) -> Vec<Op> {
    let unlisted = row.is_none();
    let row = row.unwrap_or_default();
    let held_or_offered = optional.map(|optional| {
        let kept = row.grants.iter().chain(&stated.grants);
        kept.copied().chain(optional).collect::<Vec<_>>()
    });
    let optional = held_or_offered
        .map(|known| unheld(&known, stated.optional))
        .filter(|add| !add.is_empty())
        .map(|add| Op::ChangeOptional {
            program: program.to_owned(),
            add,
            remove: Vec::new(),
        });
    let add = Grants {
        grants: unheld(&row.grants, stated.grants),
        targets: unheld(&row.targets, stated.targets),
    };
    let lacks_some = unlisted || add != Grants::default();
    let grants = lacks_some.then(|| Op::ChangeGrants {
        program: program.to_owned(),
        add,
        remove: Grants::default(),
    });
    grants.into_iter().chain(optional).collect()
}

pub fn unsaid_of_owners(
    program: &str,
    serves: Option<Serves>,
    ruled: Option<Option<bool>>,
) -> Option<Op> {
    let says_nothing = ruled == Some(None);
    let is_the_owners = serves == Some(Serves::Chosen);
    (says_nothing && is_the_owners).then(|| Op::ForOwners {
        program: program.to_owned(),
        starts: Some(false),
    })
}

/// Each of `stated` that `held` has not, once.
pub fn unheld<T: PartialEq>(held: &[T], stated: Vec<T>) -> Vec<T> {
    let mut lacking = Vec::new();
    for each in stated {
        let known = held.contains(&each) || lacking.contains(&each);
        if !known {
            lacking.push(each);
        }
    }
    lacking
}

/// What the vote for one of a row's ops lets the program do; `None` for any other op, and for one
/// that lets it do what this code has no word for, since nobody can agree to what is not said.
pub fn allows(op: &Op) -> Option<String> {
    let does = |grants: &[Capability]| {
        let is_new_here = |grant| matches!(grant, &Capability::Other(_));
        let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
        let each = each.collect::<Vec<_>>().join(", ");
        (!grants.iter().any(is_new_here)).then_some(each)
    };
    match op {
        Op::ChangeOptional { program, add, .. }
        | Op::Optional {
            program,
            grants: add,
        } => {
            let does = does(add)?;
            Some(format!(
                "Let {program}, on a node whose owner also allows it, {does}"
            ))
        }
        Op::ChangeGrants { program, add, .. }
        | Op::Grants {
            program,
            grants: Some(add),
        } => {
            let there = match add.grants.is_empty() {
                true => String::new(),
                false => format!(" and there {}", does(&add.grants)?),
            };
            let targets = match add.targets.is_empty() {
                true => String::new(),
                false => format!("; it writes to {} beside itself", add.targets.join(", ")),
            };
            Some(format!("Let {program} run on nodes{there}{targets}"))
        }
        Op::ForOwners {
            program,
            starts: Some(starts),
        } => {
            let by_itself = match starts {
                true => {
                    ", and start there by itself, with no press of theirs, on each computer somebody adds from now on"
                }
                false => ", once the owner switches it on",
            };
            Some(format!(
                "Let {program} work on a person's computer for them, their agents and whoever they lend it to{by_itself}"
            ))
        }
        _ => None,
    }
}
