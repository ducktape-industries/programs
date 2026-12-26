//! Agent Sets, direct or as the validators' vote, preserve the source ancestry of the code
//! running under their name, unless an explicit rollback names an ancestor of it; unstamped live
//! code takes any stamped candidate, and a repository this network's forge doesn't hold is the vote's.
use ::program::{Error, QueryCtx, code, section, source, unexpected_reply};
use valset_contract::{Motion, Op as Validators};

pub(crate) fn validate(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    rollback: bool,
) -> Result<(), Error> {
    let Some((programs_role, change)) = scheduled(ctx, target, payload)? else {
        return Ok(());
    };
    let candidate = match change {
        programs_contract::Change::Set(entry)
        | programs_contract::Change::Publish { entry, .. } => entry,
        _ => return Ok(()),
    };
    let asked = programs_contract::Query::Program(candidate.program.clone());
    let programs_contract::Reply::Program { entry, .. } = ctx.query(&programs_role, &asked)? else {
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
                "Set {} refused: candidate has no source commit",
                candidate.program
            ),
        ));
    };
    let candidate_source: source::Source =
        abi::decode(&bytes).map_err(|fault| Error::new(code::WRONG_STATE, fault.sentence))?;
    let Some(live_source) = live_source else {
        return Ok(());
    };
    if candidate_source.repo != live_source.repo {
        return Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: candidate repository {} differs from live Sources {}",
                candidate.program, candidate_source.repo, live_source.repo
            ),
        ));
    }
    if !forge_holds(ctx, &live_source.repo)? {
        return Ok(());
    }
    let compared = ctx.query(
        forge_contract::PROGRAM,
        &forge_contract::Query::Compare {
            repo: live_source.repo,
            from: forge_contract::Revision::Oid(live_source.commit),
            into: forge_contract::Revision::Oid(candidate_source.commit),
        },
    )?;
    let forge_contract::Reply::Compare { comparison, .. } = compared else {
        return Err(unexpected_reply(
            forge_contract::PROGRAM,
            "Compare",
            &compared,
        ));
    };
    let base = comparison.base.as_deref();
    if base == Some(comparison.from.as_str()) {
        return Ok(());
    }
    let ancestor = base == Some(comparison.into.as_str());
    match (rollback, ancestor) {
        (true, true) => Ok(()),
        (true, false) => Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: rollback candidate {} is no ancestor of live Sources {}",
                candidate.program, comparison.into, comparison.from
            ),
        )),
        (false, _) => Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: candidate {} does not descend from live Sources {}; a rollback to an ancestor is sent with rollback",
                candidate.program, comparison.into, comparison.from
            ),
        )),
    }
}

fn forge_holds(ctx: &QueryCtx, repo: &str) -> Result<bool, Error> {
    let asked = forge_contract::Query::Repo {
        repo: repo.to_owned(),
    };
    match ctx.query::<_, forge_contract::Reply>(forge_contract::PROGRAM, &asked) {
        Ok(_) => Ok(true),
        Err(refused) if refused.code == code::NOT_FOUND => Ok(false),
        Err(refused) => Err(refused),
    }
}

fn scheduled(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Option<(String, programs_contract::Change)>, Error> {
    let roles = &ctx.env().roles;
    let Some(programs_role) = roles.get(abi::role::PROGRAMS).cloned() else {
        return Ok(None);
    };
    let to_validators = roles
        .get(abi::role::VALIDATORS)
        .is_some_and(|program| program == target);
    let op = if programs_role == target {
        payload.to_vec()
    } else if to_validators {
        let motion = match abi::decode::<Validators>(payload) {
            Ok(Validators::Vote(motion) | Validators::VoteSince { motion, .. }) => motion,
            _ => return Ok(None),
        };
        match motion {
            Motion::Role { role, op } if role == abi::role::PROGRAMS => op,
            _ => return Ok(None),
        }
    } else {
        return Ok(None);
    };
    let change = match abi::decode::<programs_contract::Op>(&op)
        .map_err(|fault| ::program::invalid(fault.sentence))?
    {
        programs_contract::Op::ScheduleOver { scheduled, .. }
        | programs_contract::Op::ScheduleAfter { scheduled, .. } => scheduled.change,
        #[allow(deprecated)]
        programs_contract::Op::ScheduleOverIn { change, .. }
        | programs_contract::Op::ScheduleTold { change, .. } => change,
        _ => return Ok(None),
    };
    Ok(Some((programs_role, change)))
}
