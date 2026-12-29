//! Forge owns the labels for links to its repositories, their refs, changes, the messages of their
//! conversations, commits and the checks on them. A label's first part, before a ` · `, says which it is.
use ::program::preview::{Preview, PreviewBody};
use ::program::{Error, QueryCtx};

use crate::objects::ObjectStore;
use crate::{Named, RefKind};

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
    messaging_trait::linked_message_label(ctx, &called.title, talk, seq)
}

fn change_label(ctx: &QueryCtx, repo: String, n: u64) -> Result<Option<String>, Error> {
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

fn ref_called(name: &str) -> String {
    match RefKind::of(name) {
        Some((RefKind::Branch, branch)) => format!("branch {branch}"),
        Some((RefKind::Tag, tag)) => format!("tag {tag}"),
        None => name.to_owned(),
    }
}

fn refs_called(of: Option<RefKind>) -> &'static str {
    match of {
        None => "branches and tags",
        Some(RefKind::Branch) => "branches",
        Some(RefKind::Tag) => "tags",
    }
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some((repo, named)) = Named::read(path) else {
        return Ok(None);
    };
    let called = match named {
        Named::Change { n } => return change_label(ctx, repo, n),
        Named::Message { n, seq } => return message_label(ctx, repo, n, seq),
        Named::Repository => Some(repo.clone()),
        Named::Commit { commit } => Some(format!("{repo} {}", short(&commit))),
        Named::Check { commit, context } => Some(format!("{repo} {} · {context}", short(&commit))),
        Named::Ref { name } => Some(format!("{} in {repo}", ref_called(&name))),
        Named::Refs { of } => Some(format!("{} in {repo}", refs_called(of))),
        Named::Code { .. } => crate::code_link(path).map(|link| lines_shown(&link)),
        Named::Path { .. } => None,
    };
    Ok(called.filter(|_| crate::state::REPOS.has(ctx, &repo)))
}

fn caption(named: &Named) -> &'static str {
    match named {
        Named::Repository => "Forge repository",
        Named::Change { .. } | Named::Message { .. } => "Forge change",
        Named::Commit { .. } => "Forge commit",
        Named::Check { .. } => "Forge check",
        Named::Ref { name } => match RefKind::of(name) {
            Some((RefKind::Branch, _)) => "Forge branch",
            Some((RefKind::Tag, _)) => "Forge tag",
            None => "Forge ref",
        },
        Named::Refs { .. } => "Forge refs",
        Named::Code { .. } | Named::Path { .. } => "Forge file",
    }
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    bounds: &crate::Bounds,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some(link) = crate::code_link(path) else {
        let labelled = label(ctx, path)?.zip(Named::read(path));
        return Ok(labelled.map(|(title, (_, named))| Preview {
            title,
            caption: caption(&named).into(),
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
