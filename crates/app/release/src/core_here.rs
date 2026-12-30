//! What a released core is held against: the cores the validators' computers say they run, each by the
//! commit it was built from (README, "A newer core").
use std::collections::BTreeSet;

use ::program::{BlobId, Error, QueryCtx};
use release_protocol::Released;
use store::PageRequest;
use valset_contract::{Runs, ask};

use crate::rules::of_valset;

/// What each validator's computer says it runs, none for one that has said nothing.
fn validators_run(ctx: &QueryCtx) -> Result<Vec<Option<Runs>>, Error> {
    let validators = of_valset(ctx, ask::Validators)?;
    let mut run = vec![None; validators.len()];
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let running = of_valset(ctx, ask::Running { page })?;
        for told in running.items {
            let seat = validators.iter().position(|key| *key == told.key);
            if let Some(seat) = seat {
                run[seat] = told.runs.read();
            }
        }
        let Some(next) = running.next else {
            return Ok(run);
        };
        after = Some(next);
    }
}

/// Whether every validator's computer runs this very build. A network founded with it does from its first
/// block, and no vote of its own chose it.
pub(crate) fn runs_everywhere(ctx: &QueryCtx, released: &Released) -> Result<bool, Error> {
    let Some(commit) = released.built_from() else {
        return Ok(false);
    };
    let run = validators_run(ctx)?;
    let runs_it = |runs: &Option<Runs>| {
        let runs = runs.as_ref();
        runs.is_some_and(|runs| runs.commit == Some(commit))
    };
    Ok(!run.is_empty() && run.iter().all(runs_it))
}

/// What the validators run beside a released core that executes rules as new as it does.
pub(crate) struct AsNew {
    /// Each other build by its commit: only whoever released both knows which is newer.
    pub(crate) commits: BTreeSet<BlobId>,
    /// One that names no commit, as a build made by hand, runs too: nobody knows which is newer.
    pub(crate) has_unnamed: bool,
}

/// What runs beside `released`, which executes up to `protocol`. A build that executes less is the older
/// one, and so is that of a computer that never told what it runs.
pub(crate) fn as_new_as(
    ctx: &QueryCtx,
    released: &Released,
    protocol: u64,
) -> Result<AsNew, Error> {
    let run = validators_run(ctx)?.into_iter().flatten();
    let as_new = run.filter(|runs| runs.protocol >= protocol);
    let as_new: Vec<Option<BlobId>> = as_new.map(|runs| runs.commit).collect();
    let has_unnamed = as_new.contains(&None);
    let mut commits: BTreeSet<BlobId> = as_new.into_iter().flatten().collect();
    if let Some(same) = released.built_from() {
        commits.remove(&same);
    }
    Ok(AsNew {
        commits,
        has_unnamed,
    })
}
