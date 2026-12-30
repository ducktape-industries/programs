//! What an app's code asks of the nodes that run it beyond what the vote let it do there: the ops that
//! would let it, and what each lets, in words.
use abi::AccountNumber;
use program::requires::StatedHalo;
use program::{Error, QueryCtx, unexpected_reply};

use crate::{Callers, Capability, Does, Grants, Op, Query, Reply, asks_to, over_a_computer};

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

/// `Op::Place` for the computer whose key is `node`, as whoever asks its owner for it writes it.
pub fn placing(node: &str, program: &str, does: &[Capability], callers: &Callers) -> String {
    let powers = does.iter().filter(|grant| over_a_computer(**grant));
    let does: Vec<&str> = powers.map(|power| power.as_str()).collect();
    let callers = match callers {
        Callers::Everyone => r#""everyone""#.to_owned(),
        Callers::Named(accounts) => format!(r#"{{"named":{accounts:?}}}"#),
    };
    format!(
        r#"{{"place":{{"node":"{node}","program":"{program}","does":{does:?},"callers":{callers}}}}}"#
    )
}

/// `Op::Place` that has `program` answer `caller` too on `node`, for a program that turns `caller` away
/// there to ask its owner for. It names all the program does there, since that is what the owner lets
/// `caller` do, and `beside`, what the call turned away needs and the program may not do there yet.
pub fn letting_in(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    beside: &[Capability],
    caller: AccountNumber,
) -> Result<String, Error> {
    let callers = Callers::Named(vec![caller]);
    let does = all_it_does(ctx, node, program, beside)?;
    Ok(placing(&abi::hex(node), program, &does, &callers))
}

/// What placing a program that needs `needs` takes, of all it may ask a computer's owner for. What it can do
/// without and shows, types, reads or runs what is the owner's own waits for a yes by itself, but where some
/// program is let do it `there` already, since a node would hand it over anyway.
pub fn placed_with(
    needs: &[Capability],
    optional: &[Capability],
    there: &[Capability],
) -> Vec<Capability> {
    let comes_along = |power: &&Capability| there.contains(power) || !is_asked_apart(**power);
    let beside = optional.iter().filter(comes_along);
    let takes = needs.iter().chain(beside).copied();
    unheld(&[], takes.filter(|power| over_a_computer(*power)).collect())
}

fn is_asked_apart(power: Capability) -> bool {
    matches!(
        power,
        Capability::Shell
            | Capability::Screen
            | Capability::Input
            | Capability::Loopback
            | Capability::Command
            | Capability::Other(_)
    )
}

/// How `program` stands on `node`, whom it answers there and what it may do.
pub fn does_there(ctx: &QueryCtx, node: &[u8], program: &str) -> Result<Option<Does>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = Query::DoesThere {
        node: node.to_vec(),
        program: program.to_owned(),
    };
    match ctx.query(&halo, &asked)? {
        Reply::DoesThere(there) => Ok(there.and_then(|there| there.read())),
        other => Err(unexpected_reply(&halo, "DoesThere", &other)),
    }
}

/// What a placement of `program` on `node` names for it to do there `beside` what it does.
pub fn all_it_does(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    beside: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let mut does = match does_there(ctx, node, program)? {
        Some(Does {
            stands: Some(_),
            may,
            ..
        }) => may.0,
        Some(does) => does.placing.0,
        None => Vec::new(),
    };
    does.extend(unheld(&does, beside.to_vec()));
    Ok(does)
}

/// `Op::ChangeOptional` for what of `needs` the vote lets `program` ask for on no computer yet, as whoever
/// asks the validators for it writes it; none where nothing is left out.
pub fn offering(
    ctx: &QueryCtx,
    program: &str,
    needs: &[Capability],
) -> Result<Option<String>, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let program_named = program.to_owned();
    let row = match ctx.query(
        &halo,
        &Query::Grants {
            program: program_named.clone(),
        },
    )? {
        Reply::Grants(row) => row.unwrap_or_default().grants,
        other => return Err(unexpected_reply(&halo, "Grants", &other)),
    };
    let beside = match ctx.query(
        &halo,
        &Query::Optional {
            program: program_named,
        },
    )? {
        Reply::Optional(beside) => beside,
        other => return Err(unexpected_reply(&halo, "Optional", &other)),
    };
    let lets = [row, beside].concat();
    let powers = needs.iter().copied().filter(|need| over_a_computer(*need));
    let add: Vec<&str> = (unheld(&lets, powers.collect()).iter())
        .map(|power| power.as_str())
        .collect();
    Ok((!add.is_empty()).then(|| {
        format!(r#"{{"change_optional":{{"program":"{program}","add":{add:?},"remove":[]}}}}"#)
    }))
}

/// Whether what a program's new code lacks stays out of the vote that brings that code. A program with a
/// row may run on some computer already, and its owner lets it have each new power there, apart from any
/// update. One with no row runs on none, so the vote brings its first row with its code.
pub fn waits_for_owners(row: Option<&Grants>, lacking: &[Op]) -> bool {
    row.is_some() && lacking.iter().any(asks_an_owner)
}

/// Whether `op` lets a program newly do something over a computer.
fn asks_an_owner(op: &Op) -> bool {
    let adds = match op {
        Op::ChangeGrants { add, .. } => &add.grants,
        Op::ChangeOptional { add, .. } => add,
        _ => return false,
    };
    adds.iter().any(|grant| over_a_computer(*grant))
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
                false => format!(
                    "; it also writes to {}, signed as that node",
                    add.targets.join(", ")
                ),
            };
            Some(format!("Let {program} run on nodes{there}{targets}"))
        }
        _ => None,
    }
}
