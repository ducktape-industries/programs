//! Forge owns the labels for links to its changes.
use ::program::preview::{Preview, PreviewBody};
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

pub(crate) fn preview(
    ctx: &QueryCtx,
    bounds: &crate::Bounds,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some(link) = crate::code_link(path) else {
        let labelled = label(ctx, path)?;
        return Ok(labelled.map(|title| Preview {
            title,
            caption: "Forge change".into(),
            body: PreviewBody::Nothing,
        }));
    };
    let shown_last = link
        .first
        .saturating_add(lines.saturating_sub(1))
        .min(link.last);
    let read = crate::LineRead {
        last: shown_last,
        ..link.read()
    };
    let Some(file) = crate::reads::file_lines(ctx, bounds, &read) else {
        return Ok(None);
    };
    let name = link.path.rsplit('/').next().unwrap_or(&link.path);
    let range = match link.first == link.last {
        true => format!("L{}", link.first),
        false => format!("L{}-L{}", link.first, link.last),
    };
    let short = link.commit.get(..7).unwrap_or(&link.commit);
    let shows_no_lines = lines == 0 || file.lines.is_empty();
    let body = match shows_no_lines {
        true => PreviewBody::Nothing,
        false => PreviewBody::Lines {
            first: link.first,
            lines: file.lines,
        },
    };
    Ok(Some(Preview {
        title: format!("{name} · {range}"),
        caption: format!("{} · {} · {short}", link.repo, link.path),
        body,
    }))
}
