//! What forge keeps an object for: each ref, what an open change stands at and its reviews were written
//! at, and each squash a merge line tests. The head of a repository and what a change landed as are kept
//! for good. The last kind of root is an upload that goes on (`stages.rs`).
use ::program::{Error, ExecCtx};
use gitcore::Oid;

use crate::counts::{landed, named, unnamed};
use crate::held::{oid_from, oid_from_hex};
use crate::state::{
    CHANGES, CHANGES_BY_STATE, NAMED_BY_CHANGES, REVIEWS, load_ref, load_repo, repo_hash,
};
use crate::{Change, ChangeState, Repo, Review, Revision};

const LET_GO_AS_A_CHANGE_ENDS: u64 = 1_000;

pub(crate) fn ref_moves(
    ctx: &ExecCtx,
    repo: &str,
    reference: &[u8],
    old: Option<&[u8]>,
    new: Option<&Oid>,
) -> Result<(), Error> {
    let old = old.and_then(oid_from);
    if old.as_ref() == new {
        return Ok(());
    }
    if let Some(new) = new {
        named(ctx, new)?;
        let is_the_head = load_repo(ctx, repo)?.settings.head == reference;
        if is_the_head {
            landed(ctx, new)?;
        }
    }
    unnamed(ctx, old)
}

pub(crate) fn opens_on(ctx: &ExecCtx, name: &str, repo: &Repo, head: &[u8]) -> Result<(), Error> {
    if repo.settings.head == head {
        return Ok(());
    }
    match load_ref(ctx, name, head, repo_hash(repo))? {
        Some(target) => landed(ctx, &target),
        None => Ok(()),
    }
}

pub(crate) fn squash_moves(
    ctx: &ExecCtx,
    old: Option<&str>,
    new: Option<&str>,
) -> Result<(), Error> {
    let [old, new] = [old, new].map(|commit| commit.and_then(oid_from_hex));
    if old == new {
        return Ok(());
    }
    if let Some(new) = &new {
        named(ctx, new)?;
    }
    unnamed(ctx, old)
}

pub(crate) fn change_moves(
    ctx: &ExecCtx,
    repo: &str,
    was: Option<&Change>,
    change: &Change,
) -> Result<(), Error> {
    if change.state == ChangeState::Open {
        return match &change.from {
            Revision::Oid(source) => change_names(ctx, repo, change.n, source),
            Revision::Ref(_) => Ok(()),
        };
    }
    let ends = was.is_some_and(|was| was.state == ChangeState::Open);
    if !ends {
        return Ok(());
    }
    if change.state == ChangeState::Merged {
        for commit in landed_as(change) {
            landed(ctx, &commit)?;
        }
    }
    change_ended(ctx, repo, change.n)
}

fn landed_as(change: &Change) -> Vec<Oid> {
    let heads = change.merged_heads.iter();
    let commits: Vec<&String> = match &change.merge_oid {
        Some(commit) => vec![commit],
        None => heads.flat_map(|at| [&at.source, &at.target]).collect(),
    };
    (commits.into_iter())
        .filter_map(|commit| oid_from_hex(commit))
        .collect()
}

pub(crate) fn reviewed(
    ctx: &ExecCtx,
    repo: &str,
    change: &Change,
    review: &Review,
) -> Result<(), Error> {
    if change.state != ChangeState::Open {
        return Ok(());
    }
    change_names(ctx, repo, change.n, &review.draft.commit_oid)?;
    match &review.draft.base_oid {
        Some(base) => change_names(ctx, repo, change.n, base),
        None => Ok(()),
    }
}

fn change_names(ctx: &ExecCtx, repo: &str, n: u64, commit: &str) -> Result<(), Error> {
    let Some(commit) = oid_from_hex(commit) else {
        return Ok(());
    };
    let row = (repo.to_owned(), n, commit.as_bytes().to_vec());
    if NAMED_BY_CHANGES.has(ctx, &row) {
        return Ok(());
    }
    if named(ctx, &commit)? {
        NAMED_BY_CHANGES.insert(ctx, &row);
    }
    Ok(())
}

// A change ends in one run whatever its reviews name: what is past the bound stays named, and so held.
fn change_ended(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let kept = NAMED_BY_CHANGES
        .prefix_of(&(repo.to_owned(), n))
        .limit(LET_GO_AS_A_CHANGE_ENDS);
    let rows = NAMED_BY_CHANGES.scan(ctx, kept)?;
    for row in &rows {
        NAMED_BY_CHANGES.remove(ctx, row);
    }
    unnamed(
        ctx,
        rows.iter().filter_map(|(_, _, commit)| oid_from(commit)),
    )
}

pub(crate) fn open_changes_page(
    ctx: &ExecCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = CHANGES_BY_STATE.batch(ctx, after, limit)?;
    for ((repo, state, n), ()) in page.rows {
        if state != ChangeState::Open as u8 {
            continue;
        }
        let at = (repo, n);
        let Some(change) = CHANGES.get(ctx, &at)? else {
            continue;
        };
        change_moves(ctx, &at.0, None, &change)?;
        for (_, review) in REVIEWS.scan(ctx, REVIEWS.prefix_of(&at))? {
            reviewed(ctx, &at.0, &change, &review)?;
        }
    }
    Ok(page.next)
}
