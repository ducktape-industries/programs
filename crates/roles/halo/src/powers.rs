//! What a program may do on a computer, in words: what its code asks for beyond what the network lets it,
//! what the vote for that lets, and the placement a computer's owner is asked for.
use ::program::requires::StatedHalo;
use ::program::{Error, QueryCtx};
use abi::AccountNumber;

use crate::{Callers, Capability, Grants, Op, Permitted, ask};

/// Whether `grant` is a power over the computer the code runs on, which that computer's owner lets each
/// program have there by name (`Op::Place`). The two that aren't speak to the network alone: they run and
/// read nothing there.
pub fn over_a_computer(grant: Capability) -> bool {
    !matches!(grant, Capability::Submit | Capability::Lane)
}

pub fn asks_to(grant: Capability) -> &'static str {
    match grant {
        Capability::Http => "Call out to the web",
        Capability::Secrets => "Keep its keys sealed on that node",
        Capability::Process => "Run commands in a sandbox there",
        Capability::Workdir => "Keep a folder of its own",
        Capability::Submit => "Write to the network, signed as that node",
        Capability::Lane => "Take connections from other computers",
        Capability::Shell => "Run any command as the person who opened the app there",
        Capability::Screen => "See the screen",
        Capability::Input => "Move the mouse and type",
        Capability::Loopback => "Call the servers that listen only inside that computer",
        Capability::Command => "Start the commands a person approved for it there",
        Capability::Counts => {
            "See what each other program there asked of it, how often and how long that took"
        }
        Capability::Other(_) => "Do something too new to name here",
    }
}

/// The op that lets `program` do on computers what its code states, over what it may do as things stand
/// (`Query::Permits`); none where nothing is missing. As at founding, the first vote leaves out
/// optional powers only an owner can offer.
pub fn lacking(program: &str, stated: StatedHalo, stands: Option<Permitted>) -> Option<Op> {
    let unlisted = stands.is_none();
    let stands = stands.unwrap_or_default();
    let row = stands.grants;
    let kept = row.grants.iter().chain(&stated.grants);
    let held: Vec<Capability> = kept.chain(&stands.optional).copied().collect();
    let add = Grants {
        grants: unheld(&row.grants, stated.grants),
        targets: unheld(&row.targets, stated.targets),
    };
    let mut optional = unheld(&held, stated.optional);
    if unlisted {
        optional.retain(|power| !power.is_its_owners_alone());
    }
    let has_all = add == Grants::default() && optional.is_empty();
    let lacks_some = unlisted || !has_all;
    lacks_some.then(|| Op::Permit {
        program: program.to_owned(),
        add,
        optional,
    })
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

/// What a placement of `program` on `node` names for it to do there `beside` what it does.
pub fn all_it_does(
    ctx: &QueryCtx,
    node: &[u8],
    program: &str,
    beside: &[Capability],
) -> Result<Vec<Capability>, Error> {
    let stands = permitted(ctx, program, Some(node))?;
    let mut does = stands.map(|stands| stands.does).unwrap_or_default();
    does.extend(unheld(&does, beside.to_vec()));
    Ok(does)
}

/// `Op::Permit` for what of `needs` the vote lets `program` ask for on no computer yet, as whoever asks the
/// validators for it writes it; none where nothing is left out.
pub fn offering(
    ctx: &QueryCtx,
    program: &str,
    needs: &[Capability],
) -> Result<Option<String>, Error> {
    let stands = permitted(ctx, program, None)?.unwrap_or_default();
    let lets = [stands.grants.grants, stands.optional].concat();
    let powers = needs.iter().copied().filter(|need| over_a_computer(*need));
    let lacks = unheld(&lets, powers.collect());
    let optional: Vec<&str> = lacks.iter().map(|power| power.as_str()).collect();
    Ok((!optional.is_empty()).then(|| {
        format!(
            r#"{{"permit":{{"program":"{program}","add":{{"grants":[],"targets":[]}},"optional":{optional:?}}}}}"#
        )
    }))
}

fn permitted(
    ctx: &QueryCtx,
    program: &str,
    node: Option<&[u8]>,
) -> Result<Option<Permitted>, Error> {
    let told = ctx.ask_role(ask::Permits {
        programs: vec![program.to_owned()],
        node: node.map(<[u8]>::to_vec),
    })?;
    Ok(told.into_iter().flatten().find_map(|stands| stands.read()))
}

/// Whether what a program's new code lacks stays out of the vote that brings that code. A program that
/// may run on computers may be on some already, and their owners let it have each new power there, apart
/// from any update. One that may run on none runs on none, so the vote brings what it needs with its code.
pub fn waits_for_owners(stands: Option<&Permitted>, lacks: Option<&Op>) -> bool {
    stands.is_some() && lacks.is_some_and(asks_an_owner)
}

/// Whether `op` lets a program newly do something over a computer.
pub fn asks_an_owner(op: &Op) -> bool {
    let Op::Permit { add, optional, .. } = op else {
        return false;
    };
    let mut adds = add.grants.iter().chain(optional);
    adds.any(|grant| over_a_computer(*grant))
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

/// What the vote for a `Permit` lets the program do, a sentence for each part of it; none for any other
/// op, and for one that lets it do what this code has no word for, since nobody can agree to what is not
/// said.
pub fn allows(op: &Op) -> Option<Vec<String>> {
    let Op::Permit {
        program,
        add,
        optional,
    } = op
    else {
        return None;
    };
    let runs = runs_on_nodes(program, add)?;
    let offered = said(optional)?;
    let offered = (!optional.is_empty())
        .then(|| format!("Let {program}, on a node whose owner also allows it, {offered}"));
    let adds_nothing_needed = *add == Grants::default();
    let runs = (!adds_nothing_needed || offered.is_none()).then_some(runs);
    Some(runs.into_iter().chain(offered).collect())
}

fn runs_on_nodes(program: &str, add: &Grants) -> Option<String> {
    let there = match add.grants.is_empty() {
        true => String::new(),
        false => format!(" and there {}", said(&add.grants)?),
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

/// What the grants let a program do, or none where one of them has no word here.
fn said(grants: &[Capability]) -> Option<String> {
    let has_no_word = |grant: &Capability| matches!(grant, Capability::Other(_));
    let each = grants.iter().map(|grant| asks_to(*grant).to_lowercase());
    let each = each.collect::<Vec<_>>().join(", ");
    (!grants.iter().any(has_no_word)).then_some(each)
}
