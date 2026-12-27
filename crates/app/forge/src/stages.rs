//! What an upload in more than one run keeps until its ref comes: each object a run stored, by who
//! staged it and into which repository.
use ::program::{Error, ExecCtx};
use gitcore::Oid;

use crate::Principal;
use crate::state::{STAGED_BY, STAGED_IN, load_bounds};

const GIVEN_UP_A_RUN: u64 = 1_500;

pub(crate) fn staged(ctx: &ExecCtx, by: &Principal, repo: &str, oids: &[Oid]) {
    for oid in oids {
        let oid = oid.as_bytes().to_vec();
        STAGED_IN.insert(ctx, &(by.clone(), repo.to_owned(), oid.clone()));
        STAGED_BY.insert(ctx, &(oid, by.clone(), repo.to_owned()));
    }
}

pub(crate) fn given_up(ctx: &ExecCtx, by: &Principal, repo: String) -> Result<bool, Error> {
    let bound = load_bounds(ctx)?.push_walk.min(GIVEN_UP_A_RUN);
    let theirs = STAGED_IN.prefix_of(&(by.clone(), repo)).limit(bound);
    let stages = STAGED_IN.scan(ctx, theirs)?;
    let more = stages.len() as u64 == bound;
    for (by, repo, oid) in stages {
        STAGED_BY.remove(ctx, &(oid.clone(), by.clone(), repo.clone()));
        STAGED_IN.remove(ctx, &(by, repo, oid));
    }
    Ok(more)
}

#[cfg(test)]
mod tests;
