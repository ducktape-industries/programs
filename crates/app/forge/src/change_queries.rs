//! The change queries: one change with its reviews, and the reviews a person is asked for across
//! every repository.

use ::program::{Error, QueryCtx};
use store::Listing;

use crate::ops::require_named;
use crate::state::{
    AUTHORED, CHANGES_LISTED, INVOLVED, REVIEWS, REVIEWS_ASKED, load_change, load_repo, load_review,
};
use crate::*;

/// One change, its two heads, and a page of its reviews.
pub fn change(
    ctx: &QueryCtx,
    height: u64,
    repo: &str,
    n: u64,
    listing: &Listing,
) -> Result<Reply, Error> {
    let change = load_change(ctx, repo, n)?;
    let (source_head, target_head) = crate::change_heads::load(ctx, repo, &change)?;
    let reviews = REVIEWS
        .page_of(ctx, &(repo.to_owned(), n), listing)?
        .map(|(_, review)| review);
    Ok(Reply::Change {
        height,
        change,
        source_head,
        target_head,
        reviews,
    })
}

pub fn review_requests(
    ctx: &QueryCtx,
    principal: &Principal,
    listing: &Listing,
) -> Result<PageResponse<ChangeSummary>, Error> {
    require_named(principal)?;
    let asked = match CHANGES_LISTED.whole(ctx)? {
        true => REVIEWS_ASKED,
        false => INVOLVED,
    };
    let page = asked.page_of(ctx, principal, listing)?;
    let mut items = Vec::new();
    for (_, repo, n) in &page.items {
        let change = load_change(ctx, repo, *n)?;
        if asks_review(ctx, repo, &change, principal)? {
            items.push(summary(repo, &change));
        }
    }
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn asks_review(
    ctx: &QueryCtx,
    repo: &str,
    change: &Change,
    principal: &Principal,
) -> Result<bool, Error> {
    let asked = change.state == ChangeState::Open && change.reviewers.contains(principal);
    if !asked {
        return Ok(false);
    }
    let theirs = AUTHORED.prefix_of(&(repo.to_owned(), change.n, principal.clone()));
    let Some((_, _, _, newest)) = AUTHORED.scan(ctx, theirs.reverse().limit(1))?.pop() else {
        return Ok(true);
    };
    let (source, _) = crate::change_heads::load(ctx, repo, change)?;
    let Some(source) = source else {
        return Ok(true);
    };
    let review = load_review(ctx, repo, change.n, newest)?;
    let hash = crate::state::repo_hash(&load_repo(ctx, repo)?);
    let head = crate::state::parse_oid(hash, &source)?;
    let reviewed = crate::state::parse_oid(hash, &review.draft.commit_oid)?;
    let covered = crate::covers::one_covers(ctx, repo, &change.into, &[reviewed].into(), &head)?;
    Ok(!covered)
}

pub(crate) fn summary(repo: &str, change: &Change) -> ChangeSummary {
    ChangeSummary {
        repo: repo.into(),
        n: change.n,
        from: change.from.clone(),
        into: change.into.clone(),
        title: change.title.clone(),
        author: change.author.clone(),
        state: change.state,
        updated_height: change.updated_height,
        review_count: change.review_count,
        comment_count: change.comment_count,
        verdicts: change.verdicts,
    }
}
