//! Several motions put to one vote (`Motion::Together`), and which motion takes the place of another
//! because it changes all that the other does (README, "Several at once").
use std::collections::BTreeSet;

use ::program::{BlobId, Ctx, Error, ExecCtx, ProgramId, QueryCtx, Reply, invalid, wrong_state};
use awaits_contract::{Ends as _, Unhindered, WorkEnd};
use programs_contract::{Change, Op as Programs};

use crate::rules::{self, SENT, named};
use crate::stands::admissible;
use crate::{Motion, Op, Outcome, Part};

pub(crate) fn programs_op(role: &str, op: &[u8]) -> Option<Programs> {
    let is_for_programs = role == abi::role::PROGRAMS;
    is_for_programs.then(|| abi::decode(op).ok()).flatten()
}

fn of_changes<T>(role: &str, op: &[u8], read: impl Fn(&Change) -> Option<T>) -> Vec<T> {
    let op = programs_op(role, op);
    let changes = op.iter().flat_map(Programs::changes);
    changes.filter_map(read).collect()
}

/// The programs an op of the vote's changes, by name.
pub(crate) fn programs_changed(role: &str, op: &[u8]) -> Vec<ProgramId> {
    of_changes(role, op, |change| Some(change.program().to_owned()))
}

/// The code an op of the vote's brings to the programs role.
pub(crate) fn code_brought(role: &str, op: &[u8]) -> Vec<BlobId> {
    of_changes(role, op, Change::code)
}

/// What a motion changes, a name for each thing another motion could change too. A part that goes
/// with a program's change is part of that change, and no thing of its own.
pub(crate) fn things(ctx: &QueryCtx, motion: &Motion) -> BTreeSet<String> {
    let one = |thing: &str| BTreeSet::from([thing.to_owned()]);
    match motion {
        Motion::Core(_) | Motion::CoreUpdate(_) => one("core"),
        Motion::Web { .. } | Motion::WebUpdate(_) => one("web"),
        Motion::Upgrade(_) | Motion::UpgradeVouched(_) | Motion::Begin(_) => one("rules"),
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
                    programs.map(|name| format!("program/{name}")).collect()
                }
            }
        }
        _ => itself(ctx, motion),
    }
}

fn itself(ctx: &QueryCtx, motion: &Motion) -> BTreeSet<String> {
    BTreeSet::from([format!("motion/{}", abi::hex(&named(ctx, motion)))])
}

/// Whether one motion changes all that another does, so that nobody needs the other beside it.
pub(crate) fn takes_the_place_of(ctx: &QueryCtx, motion: &Motion, other: &Motion) -> bool {
    let is_another = motion != other;
    is_another && things(ctx, other).is_subset(&things(ctx, motion))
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
    rules::decide(ctx, &motion, Outcome::Each(outcomes.clone()));
    if !goes_on {
        return over(ctx, &motion, &outcomes);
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
        untaken.extend(not_taken(role, op, &answer));
        outcomes[at] = match &answer {
            Ok(_) => Outcome::Applied,
            Err(refusal) => rules::left_out(refusal),
        };
        rules::became(ctx, &motion, Outcome::Each(outcomes.clone()))?;
    }
    over(ctx, &motion, &outcomes)
}

async fn sent(ctx: &Ctx, role: &str, op: &[u8]) -> Result<Vec<u8>, Error> {
    let program = ctx.env().role(role)?.clone();
    ctx.call_raw(program, op).await
}

/// The programs an op was to change and did not.
fn not_taken(role: &str, op: &[u8], answer: &Result<Vec<u8>, Error>) -> Vec<ProgramId> {
    let Ok(answer) = answer else {
        return programs_changed(role, op);
    };
    match programs_op(role, op) {
        Some(Programs::ScheduleTogether { .. }) => {
            abi::decode(answer).unwrap_or_else(|_| programs_changed(role, op))
        }
        _ => Vec::new(),
    }
}

fn over(ctx: &ExecCtx, motion: &Motion, outcomes: &[Outcome]) -> Result<(), Error> {
    let left_out = outcomes.iter().filter_map(|outcome| match outcome {
        Outcome::Refused { why, .. } => Some(why.as_str()),
        _ => None,
    });
    let left_out: Vec<&str> = left_out.collect();
    let (count, all) = (left_out.len(), outcomes.len());
    let why = left_out.join("; ");
    let end = if count == 0 {
        WorkEnd::done("the motion passed, and each part of it was carried out")
    } else if count == all {
        WorkEnd::failed(format!(
            "the motion passed, and no part of it could be carried out: {why}"
        ))
    } else {
        WorkEnd::done(format!(
            "the motion passed, and {count} of its {all} parts were left out: {why}"
        ))
    };
    Unhindered(ctx).end(&named(ctx, motion), end)
}
