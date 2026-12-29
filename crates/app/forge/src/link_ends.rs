//! What ends a wait at each address forge announces at (`announced`), read from the rows it announces
//! from: a change until it is merged or closed, a check until it has ended, a commit until every check
//! told of there has, and a ref or a repository at the next move.
use ::program::{Error, QueryCtx};
use store::ends::WaitEnd;

use crate::objects::ObjectStore;
use crate::ops::refusal_of;
use crate::state::{CHANGES, REPOS, STATUSES, load_bounds, parse_oid, repo_hash};
use crate::{Change, ChangeState, CheckState, CommitStatus, Named};

pub(crate) fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let Some((repo, named)) = Named::read(path) else {
        return Ok(None);
    };
    match named {
        Named::Change { n } => {
            let announced = path == crate::change_path(&repo, n);
            let change = CHANGES.get(ctx, &(repo.clone(), n))?;
            let change = change.filter(|_| announced);
            Ok(change.map(|change| of_change(&repo, &change)))
        }
        Named::Check { commit, context } => of_checks(ctx, &repo, &commit, Some(&context)),
        Named::Commit { commit } => of_checks(ctx, &repo, &commit, None),
        Named::Repository | Named::Ref { .. } | Named::Refs { .. } => {
            Ok(REPOS.has(ctx, &repo).then_some(WaitEnd::Comes))
        }
        Named::Message { .. } | Named::Code { .. } | Named::Path { .. } => Ok(None),
    }
}

fn of_change(repo: &str, change: &Change) -> WaitEnd {
    let n = change.n;
    let text = match (&change.state, &change.merge_oid) {
        (ChangeState::Open, _) => return WaitEnd::Comes,
        (ChangeState::Merged, Some(oid)) => format!("change {n} in {repo} merged as {oid}"),
        (ChangeState::Merged, None) => format!("change {n} in {repo} merged"),
        (ChangeState::Closed, _) => format!("change {n} in {repo} closed"),
    };
    WaitEnd::Came { text }
}

fn of_checks(
    ctx: &QueryCtx,
    repo: &str,
    commit: &str,
    context: Option<&str>,
) -> Result<Option<WaitEnd>, Error> {
    let Some(held) = REPOS.get(ctx, &repo.to_owned())? else {
        return Ok(None);
    };
    let at = (repo.to_owned(), commit.to_owned());
    let named = |status: &CommitStatus| context.is_none_or(|context| context == status.context);
    let told: Vec<CommitStatus> = (STATUSES.scan(ctx, STATUSES.prefix_of(&at))?.into_iter())
        .map(|(_, status)| status)
        .filter(named)
        .collect();
    if told.is_empty() {
        let Ok(oid) = parse_oid(repo_hash(&held), commit) else {
            return Ok(None);
        };
        let store = ObjectStore::querying(ctx, &load_bounds(ctx)?, 1);
        let known = store.held(&oid).map_err(refusal_of)?.is_some();
        return Ok(known.then_some(WaitEnd::Comes));
    }
    let goes = |status: &CommitStatus| status.state == CheckState::Pending;
    if told.iter().any(goes) {
        return Ok(Some(WaitEnd::Comes));
    }
    let ended = told
        .iter()
        .map(|status| format!("{} {}", status.context, status.state.word()));
    let ended: Vec<String> = ended.collect();
    let text = format!("on {commit} in {repo}: {}", ended.join(", "));
    Ok(Some(WaitEnd::Came { text }))
}
