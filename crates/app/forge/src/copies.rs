//! A repository here that is a copy of one elsewhere, such as forge-sync's mirror of a linked
//! network's. What only copies it can't take a change, so whoever brings one is told where it lives.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};

use crate::changes::enforce_record_size;
use crate::state::{LIVES_AT, load_repo};

pub(crate) fn lives_at(ctx: &ExecCtx, repo: &str, at: Option<String>) -> Result<(), Error> {
    load_repo(ctx, repo)?;
    let repo = repo.to_owned();
    let Some(at) = at else {
        LIVES_AT.remove(ctx, &repo);
        return Ok(());
    };
    let is_a_link = ["duck://", "https://"]
        .iter()
        .any(|scheme| at.len() > scheme.len() && at.starts_with(scheme));
    if !is_a_link {
        return Err(invalid(format!(
            "{at:?} is no link of a repository: at begins with duck:// or https://, or is null where {repo} lives here"
        )));
    }
    enforce_record_size(ctx, &at)?;
    LIVES_AT.put(ctx, &repo, &at);
    Ok(())
}

pub(crate) fn takes_changes(ctx: &QueryCtx, repo: &str) -> Result<(), Error> {
    lives_elsewhere(ctx, repo)?.map_or(Ok(()), |says| Err(wrong_state(says)))
}

pub(crate) fn lives_elsewhere(ctx: &QueryCtx, repo: &str) -> Result<Option<String>, Error> {
    let at = LIVES_AT.get(ctx, &repo.to_owned())?;
    Ok(at.map(|at| {
        format!(
            "{repo} here is a copy of {at}, and nothing it took here would reach that one: open the change there. Where that is on a linked network, `## Send a fix to a linked network's repository` in this program's guide has the ops"
        )
    }))
}
