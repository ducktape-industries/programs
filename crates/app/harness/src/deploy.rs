//! Agent Sets, direct or as the validators' vote, preserve the source ancestry of the code running
//! under their name, whatever repository each names, unless an explicit rollback names an ancestor
//! of it. Whoever may Set decides alone where the network holds no history the live code's commit is in.
use ::program::{Error, QueryCtx, code, section, source};
use forge_trait::Lineage;
use programs_role::{Change, ask};
use validators_role::{Motion, Op as Validators};

pub(crate) fn validate(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    rollback: bool,
) -> Result<(), Error> {
    if ctx.env().roles.get(abi::role::PROGRAMS).is_none() {
        return Ok(());
    }
    for change in scheduled(ctx, target, payload) {
        descends(ctx, change, rollback)?;
    }
    Ok(())
}

fn descends(ctx: &QueryCtx, change: Change, rollback: bool) -> Result<(), Error> {
    let candidate = match change {
        Change::Set(entry) | Change::Publish { entry, .. } => entry,
        _ => return Ok(()),
    };
    let (_, entry) = ctx.ask_role(ask::Program(candidate.program.clone()))?;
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

fn scheduled(ctx: &QueryCtx, target: &str, payload: &[u8]) -> Vec<Change> {
    let env = ctx.env();
    let is_role = |role: &str| {
        let filled_by = env.roles.get(role);
        filled_by.is_some_and(|program| program == target)
    };
    if is_role(abi::role::PROGRAMS) {
        return changes(payload);
    }
    if !is_role(abi::role::VALIDATORS) {
        return Vec::new();
    }
    match abi::decode::<Validators>(payload) {
        Ok(Validators::Vote(motion) | Validators::VoteSince { motion, .. }) => voted(&motion),
        _ => Vec::new(),
    }
}

fn voted(motion: &Motion) -> Vec<Change> {
    match motion {
        Motion::Role { role, op } if role == abi::role::PROGRAMS => changes(op),
        Motion::Together(parts) => {
            let parts = parts.iter();
            parts.flat_map(|part| voted(&part.motion())).collect()
        }
        _ => Vec::new(),
    }
}

fn changes(op: &[u8]) -> Vec<Change> {
    let read = programs_role::Op::read(op);
    read.map_or_else(Vec::new, |op| op.changes().into_iter().cloned().collect())
}
