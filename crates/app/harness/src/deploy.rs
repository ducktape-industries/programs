//! Agent Sets preserve the source ancestry of the code currently running under their name.
use ::program::{Error, QueryCtx, code, section, source, unexpected_reply};

pub(crate) fn validate(ctx: &QueryCtx, target: &str, payload: &[u8]) -> Result<(), Error> {
    let bound = ctx
        .env()
        .roles
        .get(abi::role::PROGRAMS)
        .is_some_and(|program| program == target);
    if !bound {
        return Ok(());
    }
    let change = match abi::decode::<programs::Op>(payload)
        .map_err(|fault| ::program::invalid(fault.sentence))?
    {
        programs::Op::ScheduleOver { scheduled, .. } => scheduled.change,
        programs::Op::ScheduleOverIn { change, .. } => change,
        _ => return Ok(()),
    };
    let programs::Change::Set(candidate) = change else {
        return Ok(());
    };
    let programs::Reply::Sources { programs, .. } = ctx.query(target, &programs::Query::Sources)?
    else {
        return Err(Error::new(
            code::CORRUPT,
            "programs Sources returned another reply",
        ));
    };
    let Some(live) = programs
        .into_iter()
        .find(|live| live.program == candidate.program)
    else {
        return Ok(());
    };
    if live.code == candidate.code {
        return Ok(());
    }
    let programs::Provenance::Commit(live_source) = live.source else {
        return Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: live Sources has no readable source commit",
                candidate.program
            ),
        ));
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
    if candidate_source.repo != live_source.repo {
        return Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: candidate repository {} differs from live Sources {}",
                candidate.program, candidate_source.repo, live_source.repo
            ),
        ));
    }
    let compared = ctx.query(
        forge::PROGRAM,
        &forge::Query::Compare {
            repo: live_source.repo,
            from: forge::Revision::Oid(live_source.commit),
            into: forge::Revision::Oid(candidate_source.commit),
        },
    )?;
    let forge::Reply::Compare { comparison, .. } = compared else {
        return Err(unexpected_reply(forge::PROGRAM, "Compare", &compared));
    };
    if comparison.base.as_deref() != Some(comparison.from.as_str()) {
        return Err(Error::new(
            code::WRONG_STATE,
            format!(
                "Set {} refused: candidate {} does not descend from live Sources {}",
                candidate.program, comparison.into, comparison.from
            ),
        ));
    }
    Ok(())
}
