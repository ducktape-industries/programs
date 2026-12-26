//! Agent Sets, direct or as the validators' vote, preserve the source ancestry of the code running
//! under their name, whatever repository each names, unless an explicit rollback names an ancestor
//! of it. Whoever may Set decides alone where the live code's commit isn't in this network's forge.
use ::program::{Error, QueryCtx, code, section, source, unexpected_reply};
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
    let (live, next) = (&live_source.commit, &candidate_source.commit);
    let mut named = vec![live_source.repo.as_str(), candidate_source.repo.as_str()];
    named.dedup();
    let Some(repo) = repository_holding(ctx, live, named)? else {
        return Ok(());
    };
    let refused = |why: String| {
        let sentence = format!("Set {} refused: {why}", candidate.program);
        Error::new(code::WRONG_STATE, sentence)
    };
    let comparison = compared(ctx, repo, live, next).map_err(|failed| match failed.code.as_str() {
        code::NOT_FOUND => refused(format!(
            "this network's forge holds the live commit {live} but not the candidate's {next}, so it cannot tell whether one descends from the other; push {next} to a repository here, then send this again"
        )),
        _ => failed,
    })?;
    let (from, into) = (comparison.from.as_str(), comparison.into.as_str());
    let base = comparison.base.as_deref();
    if base == Some(from) {
        return Ok(());
    }
    let ancestor = base == Some(into);
    match (rollback, ancestor) {
        (true, true) => Ok(()),
        (true, false) => Err(refused(format!(
            "rollback candidate {into} is no ancestor of live Sources {from}; a rollback goes to a commit {from} was built on"
        ))),
        (false, true) => Err(refused(format!(
            "candidate {into} does not descend from live Sources {from}, which was built on it; to go back to it, send this with rollback"
        ))),
        (false, false) => Err(refused(format!(
            "candidate {into} does not descend from live Sources {from}; merge {from} into its branch, build that and send it"
        ))),
    }
}

fn repository_holding<'a>(
    ctx: &QueryCtx,
    commit: &str,
    named: Vec<&'a str>,
) -> Result<Option<&'a str>, Error> {
    for repo in named {
        match compared(ctx, repo, commit, commit) {
            Ok(_) => return Ok(Some(repo)),
            Err(failed) => match failed.code.as_str() {
                code::NOT_FOUND | code::INVALID_INPUT | code::UNKNOWN_PROGRAM => {}
                _ => return Err(failed),
            },
        }
    }
    Ok(None)
}

fn compared(
    ctx: &QueryCtx,
    repo: &str,
    from: &str,
    into: &str,
) -> Result<forge_contract::Comparison, Error> {
    let asked = forge_contract::Query::Compare {
        repo: repo.to_owned(),
        from: forge_contract::Revision::Oid(from.to_owned()),
        into: forge_contract::Revision::Oid(into.to_owned()),
    };
    match ctx.query(forge_contract::PROGRAM, &asked)? {
        forge_contract::Reply::Compare { comparison, .. } => Ok(comparison),
        other => Err(unexpected_reply(forge_contract::PROGRAM, "Compare", &other)),
    }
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
