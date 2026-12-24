//! How a change merges where it stands: the op that merges it now with the heads it expects, or what
//! stands in its way, by the rules those ops refuse by.
use ::program::{Error, QueryCtx};

use crate::reads::{compare_reads, counted, reading};
use crate::state::{MERGE_PLACE, REVIEW_REQUIRED, archived, load_change};
use crate::{Bounds, Change, ChangeState, MergeStanding, MergeWay, Mergeability};

const OVER: &str = "This change is no longer open";
const ARCHIVED: &str = "This repository is archived: un-archive it before merging";
const ENDPOINT_GONE: &str = "One of the endpoints of this change no longer exists: restore the missing branch or open a change with existing endpoints";
const UP_TO_DATE: &str =
    "The target already contains this change: close the change or push new changes before merging";
const UNRELATED: &str = "The endpoints share no history: choose endpoints with shared history or apply the changes manually";
const UNREVIEWED: &str = "This repository merges only reviewed changes: a reviewer this change names, other than its author, has yet to approve it as it is now";

pub(crate) fn standing(
    ctx: &QueryCtx,
    bounds: &Bounds,
    repo: &str,
    n: u64,
) -> Result<MergeStanding, Error> {
    let change = load_change(ctx, repo, n)?;
    let review_required = REVIEW_REQUIRED.has(ctx, &repo.to_owned());
    let left = match change.state {
        ChangeState::Open => crate::line::last_left(ctx, repo, n)?,
        ChangeState::Merged | ChangeState::Closed => None,
    };
    Ok(MergeStanding {
        way: way(ctx, bounds, repo, &change, review_required)?,
        review_required,
        left,
    })
}

fn way(
    ctx: &QueryCtx,
    bounds: &Bounds,
    repo: &str,
    change: &Change,
    review_required: bool,
) -> Result<MergeWay, Error> {
    let blocked = |why: &str| {
        Ok(MergeWay::Blocked {
            why: why.to_owned(),
        })
    };
    if change.state != ChangeState::Open {
        return blocked(OVER);
    }
    if archived(ctx, repo) {
        return blocked(ARCHIVED);
    }
    let (Some(source), Some(target)) = crate::change_heads::load(ctx, repo, change)? else {
        return blocked(ENDPOINT_GONE);
    };
    if MERGE_PLACE.has(ctx, &(repo.to_owned(), change.n)) {
        return Ok(MergeWay::Waiting);
    }
    let read = reading(ctx, repo, bounds, compare_reads(bounds))?;
    let (head, into) = (read.oid(&source)?, read.oid(&target)?);
    let compared = counted(ctx, &read, repo, &change.from, into)?;
    let alone = match compared.mergeability {
        Mergeability::UpToDate => return blocked(UP_TO_DATE),
        Mergeability::Unrelated => return blocked(UNRELATED),
        Mergeability::FastForward => MergeWay::Merge {
            expected_into: target,
            expected_from: source.clone(),
            result: compared.from,
        },
        Mergeability::Diverged => MergeWay::SquashMerge {
            expected_into: target,
            expected_from: source.clone(),
        },
    };
    if review_required && !crate::changes::reviewed(ctx, repo, change, &head)? {
        return blocked(UNREVIEWED);
    }
    if let Some(failed) = crate::line::failed_head(ctx, repo, &source)? {
        return blocked(&failed);
    }
    Ok(match crate::line::requires_statuses(ctx, repo)? {
        true => MergeWay::MergeAsk {
            expected_from: source,
        },
        false => alone,
    })
}
