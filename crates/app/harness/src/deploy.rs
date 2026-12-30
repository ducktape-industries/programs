//! Agent Sets, direct or as the validators' vote, preserve the source ancestry of the code running
//! under their name, whatever repository each names, unless an explicit rollback names an ancestor
//! of it. Whoever may Set decides alone where the network holds no history the live code's commit is in.
use ::program::{Error, QueryCtx, code, section, source};
use forge_trait::Lineage;
use valset_contract::{Motion, Op as Validators};

pub(crate) fn validate(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    rollback: bool,
) -> Result<(), Error> {
    let Some(programs_role) = ctx.env().roles.get(abi::role::PROGRAMS).cloned() else {
        return Ok(());
    };
    for change in scheduled(ctx, target, payload)? {
        descends(ctx, &programs_role, change, rollback)?;
    }
    Ok(())
}

fn descends(
    ctx: &QueryCtx,
    programs_role: &str,
    change: programs_contract::Change,
    rollback: bool,
) -> Result<(), Error> {
    let candidate = match change {
        programs_contract::Change::Set(entry)
        | programs_contract::Change::Publish { entry, .. } => entry,
        _ => return Ok(()),
    };
    let asked = programs_contract::Query::Program(candidate.program.clone());
    let programs_contract::Reply::Program { entry, .. } = ctx.query(programs_role, &asked)? else {
        return Err(Error::new(
            code::CORRUPT,
            "programs Program returned another reply",
        ));
    };
    let Some(live) = entry else {
        return Ok(());
    };
    if live.code == candidate.code {
        return Ok(());
    }
    let unreadable = || {
        Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: live Sources has no readable source commit",
                candidate.program
            ),
        )
    };
    let live_source = match section::read(ctx, live.code, source::SECTION) {
        Ok(Some(bytes)) => Some(abi::decode::<source::Source>(&bytes).map_err(|_| unreadable())?),
        Ok(None) => None,
        Err(_) => return Err(unreadable()),
    };
    let Some(bytes) = section::read(ctx, candidate.code, source::SECTION)? else {
        return Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: candidate has no source commit; pack it from a committed checkout, which stamps one",
                candidate.program
            ),
        ));
    };
    let candidate_source: source::Source =
        abi::decode(&bytes).map_err(|fault| Error::new(code::WRONG_STATE, fault.sentence))?;
    let Some(live_source) = live_source else {
        return Ok(());
    };
    let source::Source { repo, commit: live } = live_source;
    let next = candidate_source.commit;
    let mut repos = vec![repo, candidate_source.repo];
    repos.dedup();
    let why = match forge_trait::lineage(ctx, repos, live.clone(), next.clone())? {
        Lineage::Unknown | Lineage::Descends => return Ok(()),
        Lineage::Precedes if rollback => return Ok(()),
        Lineage::Unheld => format!(
            "this network holds the live commit {live} but not the candidate's {next}, so it cannot tell whether one descends from the other; push {next} to a repository here, then send this again"
        ),
        Lineage::Precedes => format!(
            "candidate {next} does not descend from live Sources {live}, which was built on it; to go back to it, send this with rollback"
        ),
        Lineage::Apart if rollback => format!(
            "rollback candidate {next} is no ancestor of live Sources {live}; a rollback goes to a commit {live} was built on"
        ),
        Lineage::Apart => format!(
            "candidate {next} does not descend from live Sources {live}; merge {live} into its branch, build that and send it"
        ),
    };
    Err(Error::new(
        code::WRONG_STATE,
        format!("Set {} refused: {why}", candidate.program),
    ))
}

fn scheduled(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Vec<programs_contract::Change>, Error> {
    let env = ctx.env();
    let is_role = |role: &str| {
        let filled_by = env.roles.get(role);
        filled_by.is_some_and(|program| program == target)
    };
    if is_role(abi::role::PROGRAMS) {
        return changes(payload);
    }
    if !is_role(abi::role::VALIDATORS) {
        return Ok(Vec::new());
    }
    match abi::decode::<Validators>(payload) {
        Ok(Validators::Vote(motion) | Validators::VoteSince { motion, .. }) => voted(&motion),
        _ => Ok(Vec::new()),
    }
}

fn voted(motion: &Motion) -> Result<Vec<programs_contract::Change>, Error> {
    match motion {
        Motion::Role { role, op } if role == abi::role::PROGRAMS => changes(op),
        Motion::Together(parts) => {
            let mut all = Vec::new();
            for part in parts {
                all.extend(voted(&part.motion())?);
            }
            Ok(all)
        }
        _ => Ok(Vec::new()),
    }
}

fn changes(op: &[u8]) -> Result<Vec<programs_contract::Change>, Error> {
    let op = abi::decode::<programs_contract::Op>(op)
        .map_err(|fault| ::program::invalid(fault.sentence))?;
    Ok(op.changes().into_iter().cloned().collect())
}
