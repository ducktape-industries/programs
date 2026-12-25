//! Whose turn it is to become the core the network adopted: who said it leaves, whether one has
//! signed as that core, and why the first one went back (`abi::protocol::Turns`).
use ::program::{Error, ExecCtx, QueryCtx};
use abi::BlobId;
use abi::version::Version;
use valset_contract::protocol::{Away, CORES, Core, Failed, Source, TURNS, Turns};

use crate::{Open, Runs, rules, schedule};

pub(crate) fn told_here(ctx: &QueryCtx) -> Result<bool, Error> {
    let in_force = schedule::in_force(ctx, ctx.env().height)?;
    Ok(in_force.is_some_and(|active| active.version >= Version::Running as u64))
}

pub(crate) fn begin(ctx: &ExecCtx, core: &Core, source: Option<Open<Source>>) -> Result<(), Error> {
    if !told_here(ctx)? {
        TURNS.remove(ctx);
        return Ok(());
    }
    let away = TURNS.get(ctx)?.map(|turns| turns.away).unwrap_or_default();
    let validators = rules::validators_run(ctx)?;
    let turns = Turns {
        decision: schedule::decisions(ctx)?,
        version: core.version,
        signed: validators.iter().flatten().any(|told| runs(core, told)),
        failed: None,
        away,
        source,
    };
    TURNS.put(ctx, &turns);
    Ok(())
}

pub(crate) fn go_on(ctx: &ExecCtx, version: Option<u64>) -> Result<(), Error> {
    match (TURNS.get(ctx)?, version) {
        (Some(turns), Some(version)) => TURNS.put(ctx, &Turns { version, ..turns }),
        _ => TURNS.remove(ctx),
    }
    Ok(())
}

pub(crate) fn told(ctx: &ExecCtx, key: &[u8], told: &Runs) -> Result<(), Error> {
    let Some(before) = TURNS.get(ctx)? else {
        return Ok(());
    };
    if !rules::validators(ctx)?.iter().any(|seated| seated == key) {
        return Ok(());
    }
    let after = match told.leaves.0 == Some(before.decision) {
        true => leaving(before.clone(), key),
        false => {
            let core = CORES.get(ctx, &before.version)?;
            back(before.clone(), core.as_ref(), key, told)
        }
    };
    if after != before {
        TURNS.put(ctx, &after);
    }
    Ok(())
}

fn leaving(mut turns: Turns, key: &[u8]) -> Turns {
    let decision = turns.decision;
    let first = turns.away.iter().find(|away| away.decision == decision);
    let taken = turns.failed.is_some() || first.is_some_and(|first| first.key != key);
    let listed = turns
        .away
        .iter()
        .any(|away| away.decision == decision && away.key == key);
    let stays = listed || (taken && !turns.signed);
    if stays {
        return turns;
    }
    turns.away.retain(|away| away.key != key);
    turns.away.push(Away {
        key: key.to_vec(),
        decision,
    });
    turns
}

fn back(mut turns: Turns, core: Option<&Core>, key: &[u8], told: &Runs) -> Turns {
    turns.away.retain(|away| away.key != key);
    turns.signed |= core.is_some_and(|core| runs(core, told));
    let went_back = told.went_back.0.as_ref().filter(|went_back| {
        let from_this = core.is_some_and(|core| names(core, &went_back.core));
        from_this && went_back.decision == Some(turns.decision)
    });
    if let Some(went_back) = went_back.filter(|_| !turns.signed && turns.failed.is_none()) {
        turns.failed = Some(Failed {
            key: key.to_vec(),
            why: went_back.why.clone(),
        });
    }
    turns
}

pub(crate) fn unseated(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
    let Some(mut turns) = TURNS.get(ctx)? else {
        return Ok(());
    };
    let before = turns.away.len();
    turns.away.retain(|away| away.key != key);
    if turns.away.len() < before {
        TURNS.put(ctx, &turns);
    }
    Ok(())
}

pub(crate) fn runs(core: &Core, told: &Runs) -> bool {
    told.core.as_ref().is_some_and(|blob| names(core, blob))
}

fn names(core: &Core, node: &BlobId) -> bool {
    core.platforms
        .iter()
        .any(|platform| platform.node.blob == *node)
}
