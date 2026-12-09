//! Exact-commit statuses reported by their senders, and each repository's required ones, which
//! its merge lines read on the commit they land.
use ::program::{Error, ExecCtx, QueryCtx, capacity, invalid};
use store::Listing;

use crate::contract::{CheckState, CommitStatus, PageResponse, Principal, Watched};
use crate::state::{STATUS_REQUIRED, STATUSES, load_bounds, load_repo, parse_oid, repo_hash};

pub(crate) struct Report {
    pub commit: String,
    pub context: String,
    pub state: CheckState,
    pub url: Option<String>,
}

pub(crate) fn status(
    ctx: &ExecCtx,
    actor: &Principal,
    repo: &str,
    report: Report,
) -> Result<(), Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let commit = parse_oid(hash, &report.commit)?.to_hex();
    let state = match report.state {
        CheckState::Superseded {
            by: Some(superseding_commit),
        } => CheckState::Superseded {
            by: Some(parse_oid(hash, &superseding_commit)?.to_hex()),
        },
        state => state,
    };
    if report.context.trim().is_empty() {
        return Err(invalid("a status names its context"));
    }
    let row = CommitStatus {
        reporter: actor.clone(),
        context: report.context,
        state,
        url: report.url,
        height: ctx.env().height,
    };
    let bound = load_bounds(ctx)?.record_bytes;
    if abi::encode(&row).len() as u64 > bound {
        return Err(capacity(format!(
            "a status is at most {bound} bytes (Bounds.record_bytes)"
        )));
    }
    crate::collect::reached(ctx, &crate::collect::hex_roots([&Some(commit.clone())]))?;
    let key = (repo.to_owned(), commit, actor.clone(), row.context.clone());
    STATUSES.put(ctx, &key, &row);
    let (repo, commit, _, _) = key;
    let event = Watched::Status {
        repo: repo.clone(),
        commit: commit.clone(),
        status: row,
    };
    crate::watchers::tell(ctx, &event)?;
    crate::line::status_reported(ctx, &repo, &commit)
}

pub(crate) fn statuses(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    listing: &Listing,
) -> Result<PageResponse<CommitStatus>, Error> {
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let commit = parse_oid(hash, commit)?.to_hex();
    Ok(STATUSES
        .page_of(ctx, &(repo.to_owned(), commit), listing)?
        .map(|(_, status)| status))
}

pub(crate) fn required_statuses(
    ctx: &QueryCtx,
    repo: &str,
    listing: &Listing,
) -> Result<PageResponse<(String, Principal)>, Error> {
    load_repo(ctx, repo)?;
    Ok(STATUS_REQUIRED
        .page_of(ctx, &repo.to_owned(), listing)?
        .map(|((_, context), reporter)| (context, reporter)))
}

pub(crate) fn set_required(
    ctx: &ExecCtx,
    repo: &str,
    context: String,
    reporter: Principal,
    required: bool,
) -> Result<(), Error> {
    load_repo(ctx, repo)?;
    if context.trim().is_empty() {
        return Err(invalid("a required status names its context"));
    }
    let key = (repo.to_owned(), context);
    match required {
        true => STATUS_REQUIRED.put(ctx, &key, &reporter),
        false => STATUS_REQUIRED.remove(ctx, &key),
    }
    crate::line::restage_repo(ctx, repo)
}
