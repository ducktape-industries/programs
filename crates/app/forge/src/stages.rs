//! What an upload in more than one run keeps until the rest of it comes: of what each run stored, each
//! object nothing else in it names, by who uploads it and into which repository. The stage of one ends as an
//! object a later run of theirs brings, or a ref they set, names it, or with `Unstage`.
use ::program::{Error, ExecCtx};
use gitcore::Oid;

use crate::Principal;
use crate::counts::{may_go, named, unnamed};
use crate::held::oid_from;
use crate::state::{STAGED_IN, Stager, load_bounds};

const GIVEN_UP_A_RUN: u64 = 1_500;

pub(crate) struct Upload<'a> {
    pub(crate) by: &'a Principal,
    pub(crate) repo: &'a str,
}

fn stage_of(by: &Stager, oid: &Oid) -> (Principal, String, Vec<u8>) {
    (by.0.clone(), by.1.clone(), oid.as_bytes().to_vec())
}

/// Whether `by` staged `oid`, whose stage is no more.
pub(crate) fn ended(ctx: &ExecCtx, by: &Stager, oid: &Oid) -> bool {
    let stage = stage_of(by, oid);
    let was_staged = STAGED_IN.has(ctx, &stage);
    if was_staged {
        STAGED_IN.remove(ctx, &stage);
    }
    was_staged
}

impl Upload<'_> {
    fn stager(&self) -> Stager {
        (self.by.clone(), self.repo.to_owned())
    }

    /// Who stages it, if they have a stage there yet.
    pub(crate) fn staged_by(&self, ctx: &ExecCtx) -> Result<Option<Stager>, Error> {
        let stager = self.stager();
        let first = STAGED_IN.prefix_of(&stager).limit(1);
        let has_a_stage = !STAGED_IN.scan(ctx, first)?.is_empty();
        Ok(has_a_stage.then_some(stager))
    }

    /// Stages what the run itself names once (`brought`), and what forge held already.
    pub(crate) fn stages<'o>(
        &self,
        ctx: &ExecCtx,
        brought: &[Oid],
        held_already: impl Iterator<Item = &'o Oid>,
    ) -> Result<(), Error> {
        let stager = self.stager();
        for oid in brought {
            if may_go(ctx, oid)? {
                STAGED_IN.insert(ctx, &stage_of(&stager, oid));
            }
        }
        for oid in held_already {
            let stage = stage_of(&stager, oid);
            let is_staged_now = may_go(ctx, oid)? && !STAGED_IN.has(ctx, &stage);
            if is_staged_now {
                named(ctx, oid)?;
                STAGED_IN.insert(ctx, &stage);
            }
        }
        Ok(())
    }

    /// They set a ref to `target`, which names it from now on.
    pub(crate) fn takes_a_ref(&self, ctx: &ExecCtx, target: &Oid) -> Result<(), Error> {
        match ended(ctx, &self.stager(), target) {
            true => unnamed(ctx, [*target]),
            false => Ok(()),
        }
    }
}

pub(crate) fn given_up(ctx: &ExecCtx, by: &Principal, repo: String) -> Result<bool, Error> {
    let bound = load_bounds(ctx)?.push_walk.min(GIVEN_UP_A_RUN);
    let theirs = STAGED_IN.prefix_of(&(by.clone(), repo)).limit(bound);
    let stages = STAGED_IN.scan(ctx, theirs)?;
    for stage in &stages {
        STAGED_IN.remove(ctx, stage);
    }
    unnamed(ctx, stages.iter().filter_map(|(_, _, oid)| oid_from(oid)))?;
    Ok(stages.len() as u64 == bound)
}

#[cfg(test)]
mod tests;
