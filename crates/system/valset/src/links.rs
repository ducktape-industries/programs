//! How a link to a vote, [vote, the motion's sha256 in hex], reads and how the vote stands.
use ::program::preview::Tone;
use ::program::{Error, QueryCtx};
use store::standings::{On, Stage, Standing};

use crate::asked::ASKED;
use crate::notices::proposed;
use crate::passed::{PASSED, done};
use crate::rules::{MOVED, VOTES, motion_of, named, quorum, validators};
use crate::seating::{self, WaitsFor};
use crate::{Done, Motion, OBJECT};

const CATCHES_UP: &str = "the computer to catch up";
const SIGNS_FIRST: &str = "an earlier change to the list of servers to take effect";

fn linked(path: &[String]) -> Option<Vec<u8>> {
    match path {
        [object, id] if object == OBJECT => abi::unhex(id),
        _ => None,
    }
}

/// The motion of an open vote, or of one people are asked for that nobody voted for yet.
pub(crate) fn open(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<Motion>, Error> {
    if let Some(asked) = ASKED.get(ctx, id)? {
        return motion_of(asked.motion.bytes()).map(Some);
    }
    for (record, _) in VOTES.all(ctx)? {
        let motion = motion_of(&record)?;
        if named(ctx, &motion) == *id {
            return Ok(Some(motion));
        }
    }
    Ok(None)
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(id) = linked(path) else {
        return Ok(None);
    };
    let motion = match open(ctx, &id)? {
        Some(motion) => Some(motion),
        None => PASSED.get(ctx, &id)?.and_then(|kept| kept.motion.read()),
    };
    let Some(motion) = motion else {
        return Ok(None);
    };
    let called = proposed(ctx, &motion)?.called;
    let mut letters = called.chars();
    let first = letters.next().map(|first| first.to_uppercase());
    Ok(first.map(|first| first.chain(letters).collect()))
}

pub(crate) fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some(id) = linked(path) else {
        return Ok(None);
    };
    let Some(since) = MOVED.get(ctx, &id)? else {
        return Ok(None);
    };
    let stage = match open(ctx, &id)? {
        Some(motion) => Some(Stage::Waiting {
            on: On::Words(approved(ctx, &motion)?),
        }),
        None => done(ctx, &id)?.map(ended),
    };
    Ok(stage.map(|stage| Standing { stage, since }))
}

fn approved(ctx: &QueryCtx, motion: &Motion) -> Result<String, Error> {
    let waits_for = seating::waits_for(ctx, motion)?.map(|waits_for| match waits_for {
        WaitsFor::ItsComputer => CATCHES_UP,
        WaitsFor::Epoch => SIGNS_FIRST,
    });
    if let Some(waits_for) = waits_for {
        return Ok(waits_for.to_owned());
    }
    let validators = validators(ctx)?;
    let mut voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    voters.retain(|voter| validators.contains(voter));
    Ok(format!(
        "{} of {} approved",
        voters.len(),
        quorum(validators.len())
    ))
}

fn ended(done: Done) -> Stage {
    let (word, tone) = match done {
        Done::UnderWay => return Stage::UnderWay,
        Done::Whole => ("Approved", Tone::Good),
        Done::InPart => ("Approved in part", Tone::Warning),
        Done::Nothing => ("Nothing done", Tone::Danger),
    };
    Stage::Over {
        word: word.to_owned(),
        tone,
    }
}
