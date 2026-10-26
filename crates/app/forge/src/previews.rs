//! Forge owns the labels for links to its changes.
use ::program::{Error, QueryCtx};
use store::{PageRequest, PageResponse};

type Labels = PageResponse<(Vec<String>, Option<String>)>;

pub(crate) fn read(
    ctx: &QueryCtx,
    mut paths: Vec<Vec<String>>,
    page: &PageRequest,
) -> Result<Labels, Error> {
    paths.sort();
    paths.dedup();
    let page = PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = abi::encode(&("link-previews", &paths));
    page.listing(ctx, scope)?.slice(&paths)?.try_map(|path| {
        let label = label(ctx, &path)?;
        Ok((path, label))
    })
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let (repo, number) = match path {
        [repo, number] => (repo, number),
        [repo, kind, number] if kind == "change" => (repo, number),
        _ => return Ok(None),
    };
    let Ok(n) = number.parse::<u64>() else {
        return Ok(None);
    };
    let Some(change) = crate::state::CHANGES.get(ctx, &(repo.clone(), n))? else {
        return Ok(None);
    };
    let state = match change.state {
        crate::ChangeState::Open => "open",
        crate::ChangeState::Closed => "closed",
        crate::ChangeState::Merged => "merged",
    };
    Ok(Some(format!("{repo} #{n} · {} · {state}", change.title)))
}
