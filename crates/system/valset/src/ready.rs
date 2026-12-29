//! Who executes a protocol version by what the nodes say they run: a version begins only where a
//! quorum does, and no seat changes hands so that the version ahead would find fewer.
use ::program::{Error, QueryCtx, invalid, wrong_state};
use valset_contract::protocol::{Activation, CORES, Core, LATEST};

use crate::{Open, Role, protocol::Source, rules, schedule, turns};

fn executes(ctx: &QueryCtx, key: &Vec<u8>, version: u64) -> Result<bool, Error> {
    let told = rules::RUNS.get(ctx, key)?.and_then(|told| told.read());
    Ok(told.is_some_and(|told| told.protocol >= version))
}

fn behind<'a>(
    ctx: &QueryCtx,
    seated: &'a [Vec<u8>],
    version: u64,
) -> Result<Vec<&'a Vec<u8>>, Error> {
    let mut behind = Vec::new();
    for key in seated {
        if !executes(ctx, key, version)? {
            behind.push(key);
        }
    }
    Ok(behind)
}

fn named(keys: &[&Vec<u8>]) -> String {
    let short = |key: &&Vec<u8>| abi::hex(&key[..key.len().min(4)]);
    keys.iter().map(short).collect::<Vec<_>>().join(", ")
}

pub(crate) fn to_begin(ctx: &QueryCtx, version: u64) -> Result<(), Error> {
    if !turns::told_here(ctx)? {
        return Err(wrong_state(format!(
            "no node says here whether it executes version {version}, and one that does not stops at it: each validator whose own node executes it votes upgrade_vouched instead"
        )));
    }
    let seated = rules::validators(ctx)?;
    let behind = behind(ctx, &seated, version)?;
    let ready = seated.len() - behind.len();
    let needed = rules::quorum(seated.len());
    if ready < needed {
        return Err(wrong_state(format!(
            "{ready} of {} validators run a core that executes version {version}, and it takes {needed}: {} move to it first",
            seated.len(),
            named(&behind)
        )));
    }
    Ok(())
}

pub(crate) fn to_vouch(ctx: &QueryCtx) -> Result<(), Error> {
    if turns::told_here(ctx)? {
        return Err(wrong_state(
            "the nodes say here which version they execute: vote upgrade",
        ));
    }
    Ok(())
}

pub(crate) fn to_vouch_for_one(voices: &[Vec<u8>]) -> Result<(), Error> {
    if voices.len() > 1 {
        return Err(wrong_state(format!(
            "this vote would count for {} validators, and upgrade_vouched says of one node that it executes the version: vote it on each with that node's own key (ducktape vote protocol upgrade)",
            voices.len()
        )));
    }
    Ok(())
}

fn ahead(ctx: &QueryCtx) -> Result<Option<Activation>, Error> {
    if !turns::told_here(ctx)? {
        return Ok(None);
    }
    let height = ctx.env().height;
    let Some(from) = LATEST.get(ctx)?.filter(|from| *from > height) else {
        return Ok(None);
    };
    schedule::in_force(ctx, from)
}

pub(crate) fn to_change_a_seat(
    ctx: &QueryCtx,
    key: &Vec<u8>,
    to: Option<Role>,
) -> Result<(), Error> {
    let Some(ahead) = ahead(ctx)? else {
        return Ok(());
    };
    let mut seated = rules::validators(ctx)?;
    let sat = seated.contains(key);
    let sits = to == Some(Role::Validator);
    let leaves_as_many = sat == sits || executes(ctx, key, ahead.version)? == sits;
    if leaves_as_many {
        return Ok(());
    }
    seated.retain(|other| other != key);
    if sits {
        seated.push(key.clone());
    }
    let behind = behind(ctx, &seated, ahead.version)?;
    let ready = seated.len() - behind.len();
    let needed = rules::quorum(seated.len());
    if ready < needed {
        return Err(wrong_state(format!(
            "version {} begins at block {}, and {ready} of the {} validators this leaves execute it, where it takes {needed}: {} do not",
            ahead.version,
            ahead.from,
            seated.len(),
            named(&behind)
        )));
    }
    Ok(())
}

pub(crate) fn asks_of_a_newcomer(
    ctx: &QueryCtx,
    validators: &[Vec<u8>],
) -> Result<Option<u64>, Error> {
    let Some(ahead) = ahead(ctx)? else {
        return Ok(None);
    };
    let ready = validators.len() - behind(ctx, validators, ahead.version)?.len();
    let spares_one = ready >= rules::quorum(validators.len() + 1);
    Ok((!spares_one).then_some(ahead.version))
}

pub(crate) fn to_replace(ctx: &QueryCtx, core: &Core) -> Result<(), Error> {
    let Some(ahead) = ahead(ctx)? else {
        return Ok(());
    };
    if CORES.get(ctx, &core.version)?.is_some() {
        return Err(wrong_state(format!(
            "version {}, which begins at block {}, has its core already: replace it from there on",
            ahead.version, ahead.from
        )));
    }
    Ok(())
}

pub(crate) fn to_run(
    source: Option<&Open<Source>>,
    in_force: Option<Activation>,
) -> Result<(), Error> {
    let executes = source.and_then(Open::read).map(|source| source.executes);
    match (executes, in_force) {
        (Some(executes), Some(in_force)) if executes < in_force.version => Err(invalid(format!(
            "this core executes up to version {executes}, and the network follows version {}",
            in_force.version
        ))),
        _ => Ok(()),
    }
}
