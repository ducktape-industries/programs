//! Several motions put to one vote (`Motion::Together`), and which motion takes the place of another
//! because it changes all that the other does (README, "Several at once").
use std::collections::BTreeSet;

use ::program::{BlobId, Ctx, Error, ExecCtx, ProgramId, QueryCtx, Reply, invalid, wrong_state};
use awaits_role::{Ends as _, Unhindered, WorkEnd};
use programs_role::{Change, Op as Programs};

use crate::rules::{self, SENT, named};
use crate::stands::admissible;
use crate::{Motion, Op, Outcome, Part, Passed, programs_changed, programs_op};

/// The code an op of the vote's brings to the programs role.
pub(crate) fn code_brought(role: &str, op: &[u8]) -> Vec<BlobId> {
    let op = programs_op(role, op);
    let changes = op.iter().flat_map(Programs::changes);
    changes.filter_map(Change::code).collect()
}

pub(crate) const RULES: &str = "rules";

/// What a motion changes, a name for each thing another motion could change too. A part that goes
/// with a program's change is part of that change, and no thing of its own.
pub(crate) fn things(ctx: &QueryCtx, motion: &Motion) -> BTreeSet<String> {
    let one = |thing: &str| BTreeSet::from([thing.to_owned()]);
    match motion {
        Motion::Core(_) | Motion::CoreUpdate(_) => one("core"),
        Motion::Web { .. } | Motion::WebUpdate(_) => one("web"),
        Motion::Upgrade(_) | Motion::UpgradeVouched(_) | Motion::Begin(_) => one(RULES),
        Motion::Together(parts) => {
            let parts = parts.iter().filter(|part| part.goes_with().is_empty());
            parts.flat_map(|part| things(ctx, &part.motion())).collect()
        }
        Motion::Role { role, op } => {
            let programs = programs_changed(role, op);
            match programs.is_empty() {
                true => itself(ctx, motion),
                false => {
                    let programs = programs.iter();
                    programs.map(program).collect()
                }
            }
        }
        _ => itself(ctx, motion),
    }
}

fn program(name: &ProgramId) -> String {
    format!("program/{name}")
}

fn itself(ctx: &QueryCtx, motion: &Motion) -> BTreeSet<String> {
    BTreeSet::from([format!("motion/{}", abi::hex(&named(ctx, motion)))])
}

/// Whether one motion changes all that another does, so that nobody needs the other beside it.
pub(crate) fn takes_the_place_of(ctx: &QueryCtx, motion: &Motion, other: &Motion) -> bool {
    let is_another = motion != other;
    is_another && is_covered(ctx, other, &things(ctx, motion))
}

pub(crate) fn is_covered(ctx: &QueryCtx, motion: &Motion, by: &BTreeSet<String>) -> bool {
    things(ctx, motion).is_subset(by)
}

/// What a motion that passed did change: the things of each part that was carried out, but for the
/// programs the programs role left out.
pub(crate) fn changed(ctx: &QueryCtx, passed: &Passed) -> BTreeSet<String> {
    let parts = passed.parts().into_iter();
    let carried_out = parts.filter(|(_, outcome)| **outcome == Outcome::Applied);
    let mut changed: BTreeSet<String> = carried_out
        .flat_map(|(motion, _)| things(ctx, &motion))
        .collect();
    for name in &passed.left_out {
        changed.remove(&program(name));
    }
    changed
}

pub(crate) fn fits(ctx: &QueryCtx, parts: &[Part]) -> Result<(), Error> {
    if parts.is_empty() {
        return Err(invalid("a Together names at least one part"));
    }
    let mut changed = BTreeSet::new();
    let mut programs = BTreeSet::new();
    for part in parts {
        if let Part::Role { role, op, with } = part {
            if let Some(program) = with.iter().find(|program| !programs.contains(*program)) {
                return Err(invalid(format!(
                    "a part goes with the change of {program}, and no part before it changes {program}"
                )));
            }
            programs.extend(programs_changed(role, op));
        }
        for thing in things(ctx, &part.motion()) {
            if !changed.insert(thing) {
                return Err(invalid(
                    "two parts change the same thing: leave one of them out",
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn sends_on(parts: &[Part]) -> bool {
    parts.iter().any(|part| matches!(part, Part::Role { .. }))
}

/// Takes up the core and the web app at once, and sends the ops of the role parts on in a run of
/// their own.
pub(crate) fn enact(ctx: &ExecCtx, parts: Vec<Part>) -> Result<(), Error> {
    let mut outcomes = Vec::new();
    for part in &parts {
        outcomes.push(begun(ctx, &part.motion())?);
    }
    let goes_on = outcomes.contains(&Outcome::Sent);
    let motion = Motion::Together(parts.clone());
    rules::decide(ctx, &motion, Outcome::Each(outcomes));
    if !goes_on {
        return over(ctx, &motion);
    }
    let itself = &ctx.env().program;
    let message = ctx.emit(itself, &Op::CarryTogether(parts), Reply::Wanted);
    SENT.put(ctx, &message.seq, &motion);
    Ok(())
}

fn begun(ctx: &ExecCtx, motion: &Motion) -> Result<Outcome, Error> {
    if let Err(refusal) = admissible(ctx, motion) {
        return Ok(rules::left_out(&refusal));
    }
    if matches!(motion, Motion::Role { .. }) {
        return Ok(Outcome::Sent);
    }
    rules::put_in_force(ctx, motion.clone())?;
    Ok(Outcome::Applied)
}

pub(crate) async fn carry(ctx: &Ctx, parts: Vec<Part>) -> Result<(), Error> {
    let motion = Motion::Together(parts.clone());
    let passed = rules::decision(ctx, &motion)?.map(|passed| passed.outcome);
    let Some(Outcome::Each(mut outcomes)) = passed else {
        return Ok(());
    };
    let mut untaken = BTreeSet::new();
    for (part, at) in parts.iter().zip(0..) {
        let Part::Role { role, op, with } = part else {
            continue;
        };
        let was_left_out = outcomes[at] != Outcome::Sent;
        if was_left_out {
            untaken.extend(programs_changed(role, op));
            continue;
        }
        let missing = with.iter().find(|program| untaken.contains(*program));
        let answer = match missing {
            Some(program) => Err(wrong_state(format!(
                "it goes with the change of {program}, which was left out"
            ))),
            None => sent(ctx, role, op).await,
        };
        let not_taken = not_taken(role, op, &answer);
        untaken.extend(not_taken.iter().cloned());
        let (outcome, left_out) = match &answer {
            Ok(_) => (Outcome::Applied, not_taken),
            Err(refusal) => (rules::left_out(refusal), Vec::new()),
        };
        let is_done = outcome == Outcome::Applied && left_out.is_empty();
        outcomes[at] = outcome;
        rules::became(ctx, &motion, Outcome::Each(outcomes.clone()), left_out)?;
        if is_done {
            let end = WorkEnd::done("another request that was approved did the same");
            crate::asked::over(ctx, &part.motion(), end)?;
        }
    }
    over(ctx, &motion)
}

async fn sent(ctx: &Ctx, role: &str, op: &[u8]) -> Result<Vec<u8>, Error> {
    let program = ctx.env().role(role)?.clone();
    ctx.call_raw(program, op).await
}

/// The programs an op was to change and did not.
pub(crate) fn not_taken(role: &str, op: &[u8], answer: &Result<Vec<u8>, Error>) -> Vec<ProgramId> {
    let Ok(answer) = answer else {
        return programs_changed(role, op);
    };
    let says_what_it_left_out = !answer.is_empty();
    match programs_op(role, op) {
        Some(Programs::Schedule { .. }) if says_what_it_left_out => {
            abi::decode(answer).unwrap_or_else(|_| programs_changed(role, op))
        }
        _ => Vec::new(),
    }
}

fn over(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let over = crate::passed::over(ctx, motion)?;
    Unhindered(ctx).end(&named(ctx, motion), over.work_end())
}
