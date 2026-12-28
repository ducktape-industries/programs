//! Whether a motion can pass in this block, only from a later one, only once enough validators run what
//! it needs, or no more.
use ::program::{Error, QueryCtx};

use crate::rules::{fits_here, scheduled};
use crate::schedule::Schedule;
use crate::{Motion, serving, turns};

pub(crate) enum Stands {
    Now,
    /// From the block the last decision on what the nodes run is active.
    From(u64, Error),
    /// Once enough validators run a core that executes the rules it begins.
    OnceRun(Error),
    Over(Error),
}

impl Stands {
    fn of_all(parts: Vec<Stands>) -> Stands {
        let first = |part: &Stands| match part {
            Stands::From(..) | Stands::OnceRun(_) => 0,
            Stands::Now => 1,
            Stands::Over(_) => 2,
        };
        parts.into_iter().min_by_key(first).unwrap_or(Stands::Now)
    }
}

/// Several motions voted as one stand as the one that has to wait does, and are over with the last.
pub(crate) fn stands(ctx: &QueryCtx, motion: &Motion) -> Result<Stands, Error> {
    let unrun = match fits_here(ctx, motion) {
        Ok(()) => None,
        Err(refusal) if may_be_run_later(ctx, motion)? => Some(refusal),
        Err(refusal) => return Ok(Stands::Over(refusal)),
    };
    if let Motion::Together(parts) = motion {
        let parts = parts.iter().map(|part| stands(ctx, &part.motion()));
        return Ok(Stands::of_all(parts.collect::<Result<_, Error>>()?));
    }
    let Err(refusal) = scheduled(ctx, motion) else {
        return Ok(unrun.map_or(Stands::Now, Stands::OnceRun));
    };
    let from = Schedule::read(ctx)?.permits_from(ctx.env().height, motion);
    Ok(match from {
        Some(block) => Stands::From(block, refusal),
        None => Stands::Over(refusal),
    })
}

/// Rules that name no block can wait for the validators, whose nodes say as they come to run them.
fn may_be_run_later(ctx: &QueryCtx, motion: &Motion) -> Result<bool, Error> {
    let begins_whenever_it_passes = matches!(motion, Motion::Begin(_));
    Ok(begins_whenever_it_passes && turns::told_here(ctx)?)
}

/// What a motion people are first asked for has to be: one no part of which is over already.
pub(crate) fn stands_whole(ctx: &QueryCtx, motion: &Motion) -> Result<Stands, Error> {
    if let Motion::Together(parts) = motion {
        for part in parts {
            let part = stands(ctx, &part.motion())?;
            if matches!(part, Stands::Over(_)) {
                return Ok(part);
            }
        }
    }
    stands(ctx, motion)
}

pub(crate) fn admissible(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    let Motion::Together(_) = motion else {
        scheduled(ctx, motion)?;
        return fits_here(ctx, motion);
    };
    match stands(ctx, motion)? {
        Stands::Now => Ok(()),
        Stands::From(_, refusal) | Stands::OnceRun(refusal) | Stands::Over(refusal) => Err(refusal),
    }
}

/// Whether the votes a motion has can still pass it, as far as what was decided since goes.
pub(crate) fn can_pass(ctx: &QueryCtx, schedule: &Schedule, motion: &Motion) -> Result<(), Error> {
    match motion {
        Motion::WebUpdate(update) => serving::follows(ctx, update),
        Motion::Together(parts) => {
            let mut first = None;
            for part in parts {
                match can_pass(ctx, schedule, &part.motion()) {
                    Ok(()) => return Ok(()),
                    Err(refusal) => first = first.or(Some(refusal)),
                }
            }
            first.map_or(Ok(()), Err)
        }
        one => {
            let env = ctx.env();
            schedule.permits(&env.chain_id, env.height, one)
        }
    }
}
