//! What passed: each motion the vote passed last, kept in its own bytes beside what became of it
//! (`Decision`), and who is told where a part of it was left out (README, "What became of a vote").
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx};
use awaits_contract::WorkEnd;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use notifications_trait::Strength;
use notifier_trait::{Actor, Reason, Words};
use scheduler_contract::run_apart;
use store::{Map, PageRequest, PageResponse, Set};

use crate::asked::ASKED;
use crate::askers::{self, Came};
use crate::notices::{carried_out, proposed, report, voters_of};
use crate::rules::{self, DECIDED, named};
use crate::{Done, Later, Motion, OBJECT, Op, Open, Outcome, Part, Passed};

/// The object a notice of what became of a vote is about, apart from the one that asks for votes: that
/// one goes back as the vote passes.
pub(crate) const RESULT: &str = "result";

const SAID: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Kept {
    pub(crate) motion: Open<Motion>,
    asked_by: Option<AccountNumber>,
    at: u64,
    answered: u64,
    left_out: Vec<ProgramId>,
    /// Whether a notice of what it left out stands, from this time or from one it passed before.
    is_told: bool,
    /// Whose word was the last it took: nobody's where a seat that went or an epoch passed it.
    by: Later<Option<AccountNumber>>,
}

pub(crate) const PASSED: Map<Vec<u8>, Kept> = Map::new("passed/");

/// The same motions by the block each passed in, the last one first.
pub(crate) const IN_ORDER: Set<(u64, Vec<u8>)> = Set::new("passed-in-order/");

fn at(height: u64, id: &[u8]) -> (u64, Vec<u8>) {
    (u64::MAX - height, id.to_vec())
}

/// Before the vote is decided, while its decision still names the block the motion passed in before this.
pub(crate) fn keep(ctx: &ExecCtx, motion: &Motion, by: Option<AccountNumber>) -> Result<(), Error> {
    let id = named(ctx, motion);
    if let Some(before) = DECIDED.get(ctx, &id)? {
        IN_ORDER.remove(ctx, &at(before.height, &id));
    }
    IN_ORDER.insert(ctx, &at(ctx.env().height, &id));
    let kept = Kept {
        motion: Open::of(motion),
        asked_by: ASKED.get(ctx, &id)?.map(|asked| asked.by),
        at: ctx.env().time,
        answered: ctx.env().height,
        left_out: Vec::new(),
        is_told: PASSED.get(ctx, &id)?.is_some_and(|before| before.is_told),
        by: Later(by),
    };
    PASSED.put(ctx, &id, &kept);
    Ok(())
}

/// A program answered an op of the motion's: `left_out` are the changes the programs role said it left out.
pub(crate) fn answered(ctx: &ExecCtx, id: &Vec<u8>, left_out: Vec<ProgramId>) -> Result<(), Error> {
    if let Some(mut kept) = PASSED.get(ctx, id)? {
        kept.answered = ctx.env().height;
        kept.left_out.extend(left_out);
        PASSED.put(ctx, id, &kept);
    }
    Ok(())
}

/// Whose word was the last a motion took to pass.
pub(crate) fn by(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<AccountNumber>, Error> {
    Ok(PASSED.get(ctx, id)?.and_then(|kept| kept.by.0))
}

pub(crate) fn passed(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<Passed>, Error> {
    let kept = PASSED.get(ctx, id)?;
    let (Some(kept), Some(decision)) = (kept, DECIDED.get(ctx, id)?) else {
        return Ok(None);
    };
    Ok(Some(Passed {
        motion: kept.motion,
        asked_by: kept.asked_by,
        at: kept.at,
        decision,
        answered: kept.answered,
        left_out: kept.left_out,
    }))
}

pub(crate) fn all(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Passed>, Error> {
    let ids = IN_ORDER.range(ctx, page)?;
    let mut items = Vec::new();
    for (_, id) in ids.items {
        items.extend(passed(ctx, &id)?);
    }
    Ok(PageResponse {
        height: ids.height,
        items,
        next: ids.next,
    })
}

/// What the vote was to do and did not, a sentence each; empty where all of it was carried out.
fn not_done(passed: &Passed) -> Vec<String> {
    let Some(motion) = passed.motion.read() else {
        return Vec::new();
    };
    let not_done = |parts: &[Part], why: &str| {
        let why = why.trim_end_matches('.');
        format!("It did not {}: {why}.", carried_out(parts))
    };
    let mut said = Vec::new();
    match (&motion, &passed.decision.outcome) {
        (Motion::Together(parts), Outcome::Each(outcomes)) => {
            for (part, outcome) in parts.iter().zip(outcomes) {
                if let Outcome::Refused { why, .. } = outcome {
                    said.push(not_done(std::slice::from_ref(part), why));
                }
            }
        }
        (Motion::Role { role, op }, Outcome::Refused { why, .. }) => {
            let part = Part::Role {
                role: role.clone(),
                op: op.clone(),
                with: Vec::new(),
            };
            said.push(not_done(&[part], why));
        }
        _ => {}
    }
    let left_out = passed.left_out.iter();
    said.extend(left_out.map(|name| format!("The change of the program {name} was left out.")));
    said
}

/// How a vote ended: how much of it was done, and what was not, in sentences.
pub(crate) struct Over {
    done: Done,
    why: String,
}

impl Over {
    /// What whoever waits on the vote hears.
    pub(crate) fn work_end(&self) -> WorkEnd {
        let why = &self.why;
        match self.done {
            Done::Nothing => WorkEnd::failed(format!(
                "the motion passed, and nothing of it was carried out: {why}"
            )),
            Done::InPart => WorkEnd::done(format!(
                "the motion passed, and part of it was left out: {why}"
            )),
            Done::Whole | Done::UnderWay => {
                WorkEnd::done("the motion passed, and all of it was carried out")
            }
        }
    }

    /// Why a vote that changed nothing did not.
    pub(crate) fn came_to_nothing(self) -> Option<String> {
        (self.done == Done::Nothing).then_some(self.why)
    }
}

/// Once every program the motion's ops went to has answered: who asked for it hears that it was done, or,
/// with who votes here, what was left out. Whoever's vote had moved to it from a motion that goes on is asked
/// for that one again.
pub(crate) fn over(ctx: &ExecCtx, motion: &Motion) -> Result<Over, Error> {
    let vote = named(ctx, motion);
    let passed = passed(ctx, &vote)?;
    let done = passed.as_ref().map_or(Done::Whole, Passed::done);
    let came = match done {
        Done::Whole | Done::UnderWay => Came::Approved(by(ctx, &vote)?),
        Done::InPart | Done::Nothing => Came::LeftOut,
    };
    askers::hear(ctx, &vote, &came)?;
    if let Some(passed) = &passed {
        rules::others_are_over(ctx, motion, passed)?;
    }
    crate::asked::tell_from_the_first(ctx);
    tell_apart(ctx, motion)?;
    Ok(Over {
        done,
        why: passed.as_ref().map(not_done).unwrap_or_default().join(" "),
    })
}

/// In a run of its own. What was told of an earlier time the motion passed is taken back there.
fn tell_apart(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let vote = named(ctx, motion);
    let all_done = passed(ctx, &vote)?.is_none_or(|passed| passed.done() == Done::Whole);
    let is_told = PASSED.get(ctx, &vote)?.is_some_and(|kept| kept.is_told);
    let nobody_hears = notifications_trait::seated(ctx).is_none();
    if (is_told || !all_done) && !nobody_hears {
        let itself = ctx.env().program.clone();
        run_apart(ctx, itself, abi::encode(&Op::TellPassed { vote }));
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, vote: &Vec<u8>) -> Result<(), Error> {
    let (Some(mut kept), Some(passed)) = (PASSED.get(ctx, vote)?, passed(ctx, vote)?) else {
        return Ok(());
    };
    let says = |to: &[AccountNumber]| {
        let itself = Actor::Program(ctx.env().program.clone());
        let told = (Reason::Result, Strength::Alert);
        report(ctx, (RESULT, vote.as_slice()), itself, told, to)
    };
    if kept.is_told {
        says(&[])?;
    }
    kept.is_told = passed.done() != Done::Whole;
    if kept.is_told {
        let mut to: BTreeSet<AccountNumber> =
            voters_of(ctx)?.still_to_vote(&[]).into_iter().collect();
        if kept.asked_by.is_some() {
            to.extend(askers::told_with_the_voters(ctx, vote)?);
        }
        says(&to.into_iter().collect::<Vec<_>>())?;
    }
    PASSED.put(ctx, vote, &kept);
    Ok(())
}

pub(crate) fn words(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<Words>, Error> {
    let Some(passed) = passed(ctx, id)? else {
        return Ok(None);
    };
    let title = match passed.done() {
        Done::Nothing => "A vote passed, but nothing of it was carried out",
        Done::InPart => "A vote passed, but part of it was left out",
        Done::Whole | Done::UnderWay => return Ok(None),
    };
    let Some(motion) = passed.motion.read() else {
        return Ok(None);
    };
    let not_done = not_done(&passed);
    let more = not_done.len().saturating_sub(SAID);
    let more = (more > 0).then(|| format!("The vote's page says the other {more}."));
    let said = not_done.into_iter().take(SAID).chain(more);
    let item = [OBJECT.to_owned(), abi::hex(id)];
    Ok(Some(Words::of(
        &ctx.env().program,
        &item,
        proposed(ctx, &motion)?.called,
        title.to_owned(),
        said.collect::<Vec<_>>().join(" "),
    )))
}

/// How much of a vote that passed was done; none for one that has not passed.
pub(crate) fn done(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<Done>, Error> {
    if let Some(passed) = passed(ctx, id)? {
        return Ok(Some(passed.done()));
    }
    let decision = DECIDED.get(ctx, id)?;
    Ok(decision.map(|decision| decision.outcome.done()))
}
