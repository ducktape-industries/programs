//! Forge owns the labels for links to its changes, the messages of their conversations, its commits and the
//! checks on them.
use ::program::preview::{Preview, PreviewBody};
use ::program::{Error, QueryCtx};

use crate::objects::ObjectStore;

fn short(commit: &str) -> &str {
    commit.get(..7).unwrap_or(commit)
}

fn lines_shown(link: &crate::CodeLink) -> String {
    let name = link.path.rsplit('/').next().unwrap_or(&link.path);
    match link.first == link.last {
        true => format!("{name} · L{}", link.first),
        false => format!("{name} · L{}-L{}", link.first, link.last),
    }
}

fn message_label(ctx: &QueryCtx, repo: String, n: u64, seq: u64) -> Result<Option<String>, Error> {
    let Some(talk) = crate::conversation::conversation(ctx, &repo, n)? else {
        return Ok(None);
    };
    let Some(called) = crate::conversation::label(ctx, &talk.kind, &talk.id)? else {
        return Ok(None);
    };
    conversations_contract::linked_message_label(ctx, &called.title, talk, seq)
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    if let Some(link) = crate::code_link(path) {
        let known = crate::state::REPOS.has(ctx, &link.repo);
        return Ok(known.then(|| lines_shown(&link)));
    }
    if let Some(check) = crate::check_link(path) {
        let known = crate::state::REPOS.has(ctx, &check.repo);
        let (repo, commit) = (&check.repo, short(&check.commit));
        return Ok(known.then(|| format!("{repo} {commit} · {}", check.context)));
    }
    if let Some((repo, commit)) = crate::commit_link(path) {
        let known = crate::state::REPOS.has(ctx, &repo);
        return Ok(known.then(|| format!("{repo} {}", short(&commit))));
    }
    if let Some((repo, n, seq)) = crate::change_message_link(path) {
        return message_label(ctx, repo, n, seq);
    }
    let Some((repo, n)) = crate::change_link(path) else {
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
        let caption = match (crate::check_link(path), crate::commit_link(path)) {
            (Some(_), _) => "Forge check",
            (None, Some(_)) => "Forge commit",
            (None, None) => "Forge change",
        };
        return Ok(labelled.map(|title| Preview {
            title,
            caption: caption.into(),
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
    let store = ObjectStore::querying(ctx, bounds, bounds.tree_walk);
    let Some(file) = crate::reads::file_lines(ctx, &store, bounds, &read) else {
        return Ok(None);
    };
    let short = short(&link.commit);
    let shows_no_lines = lines == 0 || file.lines.is_empty();
    let body = match shows_no_lines {
        true => PreviewBody::Nothing,
        false => PreviewBody::Lines {
            first: link.first,
            lines: file.lines,
        },
    };
    Ok(Some(Preview {
        title: lines_shown(&link),
        caption: format!("{} · {} · {short}", link.repo, link.path),
        body,
    }))
}
