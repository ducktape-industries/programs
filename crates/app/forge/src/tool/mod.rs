//! The forge_* tools reads, answered by forge itself: repositories, history, trees and files
//! read, found and searched, and changes listed and read, each as the JSON the tool shows.
mod answers;
mod changes;
mod commit;
mod reviews;

pub use changes::ToolOp;
pub use changes::ToolSaid;
pub(crate) use changes::{needs, run};

pub const FILES: [(&str, &str); 12] = [
    ("forge_repos", include_str!("../../tools/forge_repos.toml")),
    ("forge_log", include_str!("../../tools/forge_log.toml")),
    ("forge_tree", include_str!("../../tools/forge_tree.toml")),
    ("forge_read", include_str!("../../tools/forge_read.toml")),
    ("forge_find", include_str!("../../tools/forge_find.toml")),
    ("forge_grep", include_str!("../../tools/forge_grep.toml")),
    (
        "forge_changes",
        include_str!("../../tools/forge_changes.toml"),
    ),
    (
        "forge_change",
        include_str!("../../tools/forge_change.toml"),
    ),
    (
        "forge_change_open",
        include_str!("../../tools/forge_change_open.toml"),
    ),
    (
        "forge_change_comment",
        include_str!("../../tools/forge_change_comment.toml"),
    ),
    (
        "forge_change_close",
        include_str!("../../tools/forge_change_close.toml"),
    ),
    (
        "forge_commit",
        include_str!("../../tools/forge_commit.toml"),
    ),
];
pub use commit::{CommitArgs, CopyArg, FileArg};

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::{ChangeFilter, ChangeState, Content, EntryKind, Query, Reply, Revision};
use ::program::{Error, QueryCtx, invalid, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde_json::{Value, json};
use store::{PageRequest, PageResponse};

use ::program::unexpected_reply;
use answers::{LISTED, lines, next, page, principal, symbols};
use text_reads::sought::{Mode, Sought, answers, matched, sought};

fn range(offset: Option<u64>, length: Option<u64>) -> Result<Option<crate::ByteRange>, Error> {
    match (offset, length) {
        (None, None) => Ok(None),
        (offset, Some(len)) => Ok(Some(crate::ByteRange {
            offset: offset.unwrap_or(0),
            len,
        })),
        (Some(_), None) => Err(invalid("an offset is read with a length")),
    }
}

fn ask(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    <crate::program::Forge as ::program::Program>::query(ctx, query)
}

fn is_oid(rev: &str) -> bool {
    let hex = rev.bytes().all(|byte| byte.is_ascii_hexdigit());
    hex && (rev.len() == 40 || rev.len() == 64)
}

fn revision(rev: &str) -> Revision {
    if is_oid(rev) {
        return Revision::Oid(rev.to_ascii_lowercase());
    }
    match rev.starts_with("refs/") {
        true => Revision::Ref(rev.as_bytes().to_vec()),
        false => Revision::Ref(format!("refs/heads/{rev}").into_bytes()),
    }
}

fn spelled(revision: &Revision) -> String {
    match revision {
        Revision::Ref(name) => String::from_utf8_lossy(name).into_owned(),
        Revision::Oid(oid) => oid.clone(),
    }
}

fn head_of(ctx: &QueryCtx, repo: &str) -> Result<Revision, Error> {
    let asked = Query::Repo { repo: repo.into() };
    match ask(ctx, asked)? {
        Reply::Repo { repo, .. } => Ok(Revision::Ref(repo.repo.settings.head)),
        other => Err(unexpected_reply(crate::PROGRAM, "Repo", &other)),
    }
}

fn chosen(ctx: &QueryCtx, repo: &str, rev: &Option<String>) -> Result<Revision, Error> {
    match rev {
        Some(rev) => Ok(revision(rev)),
        None => head_of(ctx, repo),
    }
}

fn commit_of(ctx: &QueryCtx, repo: &str, rev: Revision) -> Result<String, Error> {
    if let Revision::Oid(oid) = rev {
        return Ok(oid);
    }
    let asked = Query::Log {
        repo: repo.into(),
        from: rev,
        exclude: None,
        page: PageRequest::first(1),
    };
    match ask(ctx, asked)? {
        Reply::Log { tip, .. } => Ok(tip),
        other => Err(unexpected_reply(crate::PROGRAM, "Log", &other)),
    }
}

fn every<T>(
    mut listed: impl FnMut(PageRequest) -> Result<PageResponse<T>, Error>,
) -> Result<Vec<T>, Error> {
    let mut items = Vec::new();
    let mut page = PageRequest::every();
    loop {
        let answered = listed(page)?;
        items.extend(answered.items);
        let Some(after) = answered.next else {
            return Ok(items);
        };
        page = PageRequest {
            after: Some(after),
            ..PageRequest::every()
        };
    }
}

fn reference(name: &str) -> Vec<u8> {
    match name.starts_with("refs/") {
        true => name.as_bytes().to_vec(),
        false => format!("refs/heads/{name}").into_bytes(),
    }
}

fn listed(
    ctx: &QueryCtx,
    repo: &str,
    at: &str,
    dir: &str,
) -> Result<Vec<(String, EntryKind, String)>, Error> {
    let entries = every(|page| {
        let asked = Query::Tree {
            repo: repo.into(),
            at: at.into(),
            path: dir.as_bytes().to_vec(),
            page,
        };
        match ask(ctx, asked)? {
            Reply::Tree { page, .. } => Ok(page),
            other => Err(unexpected_reply(crate::PROGRAM, "Tree", &other)),
        }
    })?;
    Ok(entries
        .into_iter()
        .map(|entry| {
            let name = String::from_utf8_lossy(&entry.name).into_owned();
            (name, entry.kind, entry.oid)
        })
        .collect())
}

fn entry_at(
    ctx: &QueryCtx,
    repo: &str,
    at: &str,
    path: &str,
) -> Result<Option<(EntryKind, String)>, Error> {
    let path = path.trim_matches('/');
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let found = match listed(ctx, repo, at, dir) {
        Ok(entries) => entries,
        Err(missing) if missing.code == ::program::code::NOT_FOUND => return Ok(None),
        Err(refused) => return Err(refused),
    };
    Ok(found
        .into_iter()
        .find(|(entry, _, _)| entry == name)
        .map(|(_, kind, id)| (kind, id)))
}

fn blob_of(
    ctx: &QueryCtx,
    repo: &str,
    id: &str,
    range: Option<crate::ByteRange>,
) -> Result<crate::BlobView, Error> {
    let asked = Query::Blob {
        repo: repo.into(),
        oid: id.into(),
        range,
    };
    match ask(ctx, asked)? {
        Reply::Blob { blob, .. } => Ok(blob),
        other => Err(unexpected_reply(crate::PROGRAM, "Blob", &other)),
    }
}

fn served(ctx: &QueryCtx, repo: &str) -> Result<u64, Error> {
    match ask(ctx, Query::Repo { repo: repo.into() })? {
        Reply::Repo { bounds, .. } => Ok(bounds.blob_bytes),
        other => Err(unexpected_reply(crate::PROGRAM, "Repo", &other)),
    }
}

fn text_of(
    ctx: &QueryCtx,
    repo: &str,
    id: &str,
    path: &str,
    advice: &str,
) -> Result<String, Error> {
    let blob = blob_of(ctx, repo, id, None)?;
    let bytes = match blob.content {
        Content::Text => blob.bytes,
        Content::Oversize => {
            let most = served(ctx, repo)?;
            let mut bytes = Vec::new();
            while (bytes.len() as u64) < blob.size {
                let at = bytes.len() as u64;
                let range = crate::ByteRange {
                    offset: at,
                    len: most,
                };
                let part = blob_of(ctx, repo, id, Some(range))?;
                if part.content != Content::Text || part.bytes.is_empty() {
                    let end = at + part.range.len;
                    return Err(invalid(format!(
                        "{path} is binary in bytes {at}..{end}: {advice}"
                    )));
                }
                bytes.extend(part.bytes);
            }
            bytes
        }
        Content::Binary | Content::Gitlink => return Err(invalid(format!("{path} is not text"))),
    };
    String::from_utf8(bytes).map_err(|_| invalid(format!("{path} is not text")))
}

fn state_name(state: ChangeState) -> &'static str {
    match state {
        ChangeState::Open => "open",
        ChangeState::Closed => "closed",
        ChangeState::Merged => "merged",
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ReposArgs {
    pub cursor: Option<String>,
}

pub(crate) struct Repos;

impl Repos {
    pub(crate) fn run(ctx: &QueryCtx, args: ReposArgs) -> Result<Value, Error> {
        match ask(
            ctx,
            Query::Repos {
                page: page(&args.cursor)?,
            },
        )? {
            Reply::Repos { page, .. } => {
                let repos: Vec<Value> = page
                    .items
                    .iter()
                    .map(|info| {
                        json!({
                            "name": info.name,
                            "owner": principal(ctx, &info.repo.owner),
                            "default_branch": String::from_utf8_lossy(&info.repo.settings.head),
                            "refs": info.repo.refs_count,
                        })
                    })
                    .collect();
                Ok(json!({ "repos": repos, "next": next(&page.next) }))
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Repos", &other)),
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct LogArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

pub(crate) struct Log;

impl Log {
    pub(crate) fn run(ctx: &QueryCtx, args: LogArgs) -> Result<Value, Error> {
        let mut page = page(&args.cursor)?;
        page.limit = args.limit;
        let asked = Query::Log {
            from: chosen(ctx, &args.repo, &args.rev)?,
            repo: args.repo,
            exclude: None,
            page,
        };
        match ask(ctx, asked)? {
            Reply::Log { tip, page, .. } => {
                let commits: Vec<Value> = page
                    .items
                    .iter()
                    .map(|commit| {
                        let message = String::from_utf8_lossy(&commit.message);
                        json!({
                            "id": commit.oid,
                            "author": String::from_utf8_lossy(&commit.author.name),
                            "time": commit.author.time,
                            "summary": message.lines().next().unwrap_or_default(),
                        })
                    })
                    .collect();
                Ok(json!({ "tip": tip, "commits": commits, "next": next(&page.next) }))
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Log", &other)),
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct TreeArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub path: Option<String>,
    pub cursor: Option<String>,
}

pub(crate) struct Tree;

impl Tree {
    pub(crate) fn run(ctx: &QueryCtx, args: TreeArgs) -> Result<Value, Error> {
        let rev = chosen(ctx, &args.repo, &args.rev)?;
        let at = commit_of(ctx, &args.repo, rev)?;
        let path = args.path.unwrap_or_default();
        let asked = Query::Tree {
            repo: args.repo,
            at: at.clone(),
            path: path.trim_matches('/').as_bytes().to_vec(),
            page: page(&args.cursor)?,
        };
        match ask(ctx, asked)? {
            Reply::Tree { page, .. } => {
                let entries: Vec<Value> = page
                    .items
                    .iter()
                    .map(|entry| {
                        json!({
                            "name": String::from_utf8_lossy(&entry.name),
                            "id": entry.oid,
                            "kind": format!("{:?}", entry.kind).to_lowercase(),
                        })
                    })
                    .collect();
                Ok(json!({ "commit": at, "entries": entries, "next": next(&page.next) }))
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Tree", &other)),
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ReadArgs {
    pub repo: String,
    pub id: Option<String>,
    pub rev: Option<String>,
    pub path: Option<String>,
    pub offset: Option<u64>,
    pub length: Option<u64>,
    pub lines: Option<(u64, u64)>,
    pub symbol: Option<String>,
    pub symbols: Option<bool>,
    pub heading: Option<String>,
    pub whole: Option<bool>,
}

pub(crate) struct Read;

impl Read {
    pub(crate) fn run(ctx: &QueryCtx, args: ReadArgs) -> Result<Value, Error> {
        let (id, path) = match (args.id, args.path) {
            (Some(id), None) => {
                if args.rev.is_some() {
                    return Err(invalid("rev goes with path; an id names one file already"));
                }
                (id, None)
            }
            (None, Some(path)) => {
                let rev = chosen(ctx, &args.repo, &args.rev)?;
                let at = commit_of(ctx, &args.repo, rev)?;
                match entry_at(ctx, &args.repo, &at, &path)? {
                    Some((EntryKind::File | EntryKind::Executable, id)) => (id, Some(path)),
                    Some(_) => return Err(invalid(format!("{path} is not a file"))),
                    None => return Err(not_found(format!("there is no {path} at {at}"))),
                }
            }
            _ => return Err(invalid("give path or id, one of them")),
        };
        let shown = path.clone().unwrap_or_else(|| id.clone());
        let outline = args.symbols.unwrap_or(false);
        let whole = args.whole.unwrap_or(false);
        let alone = [
            args.symbol.is_some(),
            args.heading.is_some(),
            outline,
            whole,
        ];
        let picks = alone.into_iter().filter(|&on| on).count();
        let narrowed = args.lines.is_some() || args.offset.is_some() || args.length.is_some();
        let not_alone = picks > 1 || (picks == 1 && narrowed);
        if not_alone {
            return Err(invalid(
                "symbol, symbols, heading and whole each go alone, without lines or a byte range",
            ));
        }
        let rust = matches!(lines::Outline::of(path.as_deref()), lines::Outline::Items);
        let rust_asked = args.symbol.is_some() || outline;
        let rust_asked_of_other = rust_asked && !rust;
        if rust_asked_of_other {
            return Err(invalid(format!(
                "symbol and symbols read Rust, and {shown} is no .rs file: read it by lines, or a markdown file by heading"
            )));
        }
        let advice = "read the bytes as a blob or choose a text range";
        let text = || text_of(ctx, &args.repo, &id, &shown, advice);
        if outline {
            let text = text()?;
            let listed: Vec<Value> = symbols::items(&text)
                .into_iter()
                .map(|item| json!({ "name": item.name, "lines": [item.first, item.last] }))
                .collect();
            return Ok(json!({
                "id": id,
                "path": path,
                "total_lines": text.split_inclusive('\n').count(),
                "symbols": listed,
            }));
        }
        let ranged = args.offset.is_some() || args.length.is_some();
        let picked = match (args.lines, &args.symbol, &args.heading) {
            (Some(_), _, _) if ranged => {
                return Err(invalid("lines or a byte range, not both"));
            }
            (Some((from, to)), _, _) => {
                let text = text()?;
                let picked = lines::range(&text, from, to)?;
                Some((text, picked))
            }
            (None, Some(symbol), _) => {
                let text = text()?;
                let picked = symbols::item(&text, symbol)?;
                Some((text, picked))
            }
            (None, None, Some(heading)) => {
                let text = text()?;
                let picked = lines::section(&text, heading)?;
                Some((text, picked))
            }
            (None, None, None) => None,
        };
        if let Some((text, picked)) = picked {
            let value = json!({ "id": id, "path": path, "size": text.len() });
            return lines::reply(&text, picked, value);
        }
        let asked = Query::Blob {
            repo: args.repo.clone(),
            oid: id.clone(),
            range: range(args.offset, args.length)?,
        };
        match ask(ctx, asked)? {
            Reply::Blob { blob, .. } => {
                let is_text = matches!(blob.content, Content::Text | Content::Oversize);
                let outlined = !ranged && !whole && is_text && blob.size > answers::WHOLE_UP_TO;
                if outlined {
                    let served_whole = blob.content == Content::Text;
                    let text = if served_whole {
                        String::from_utf8_lossy(&blob.bytes).into_owned()
                    } else {
                        text()?
                    };
                    let slices = "by lines, symbol or heading, or by offset and length";
                    let mut value =
                        lines::outline(&text, lines::Outline::of(path.as_deref()), slices);
                    value["id"] = json!(blob.oid);
                    value["path"] = json!(path);
                    value["size"] = json!(blob.size);
                    return Ok(value);
                }
                let content = match blob.content {
                    Content::Binary if blob.range.len > 0 => "binary in this range".to_owned(),
                    content => format!("{content:?}").to_lowercase(),
                };
                let mut value = json!({
                    "id": blob.oid,
                    "path": path,
                    "size": blob.size,
                    "offset": blob.range.offset,
                    "content": content,
                });
                if let Ok(text) = String::from_utf8(blob.bytes) {
                    value["text"] = json!(text);
                }
                Ok(value)
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Blob", &other)),
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ChangesArgs {
    pub repo: String,
    pub state: Option<String>,
    pub cursor: Option<String>,
}

pub(crate) struct Changes;

impl Changes {
    pub(crate) fn run(ctx: &QueryCtx, args: ChangesArgs) -> Result<Value, Error> {
        let state = match args.state.as_deref() {
            None => None,
            Some("open") => Some(ChangeState::Open),
            Some("closed") => Some(ChangeState::Closed),
            Some("merged") => Some(ChangeState::Merged),
            Some(other) => {
                return Err(::program::invalid(format!(
                    "no change state {other}: choose open, closed or merged"
                )));
            }
        };
        let asked = Query::Changes {
            repo: args.repo,
            filter: ChangeFilter {
                state,
                author: None,
                involves: None,
            },
            page: page(&args.cursor)?,
        };
        match ask(ctx, asked)? {
            Reply::Changes { page, .. } => {
                let changes: Vec<Value> = page
                    .items
                    .iter()
                    .map(|change| {
                        json!({
                            "number": change.n,
                            "title": change.title,
                            "state": state_name(change.state),
                            "author": principal(ctx, &change.author),
                            "from": spelled(&change.from),
                            "into": String::from_utf8_lossy(&change.into),
                            "reviews": change.review_count,
                            "approvals": change.verdicts.approve,
                        })
                    })
                    .collect();
                Ok(json!({ "changes": changes, "next": next(&page.next) }))
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Changes", &other)),
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct ChangeArgs {
    pub repo: String,
    pub number: u64,
    pub cursor: Option<String>,
    pub limit: Option<u64>,
    pub whole: Option<bool>,
}

pub(crate) struct Change;

impl Change {
    pub(crate) fn run(ctx: &QueryCtx, args: ChangeArgs) -> Result<Value, Error> {
        let window = reviews::Window::read(&args)?;
        let asked = Query::Change {
            repo: args.repo,
            n: args.number,
            page: window.page()?,
        };
        match ask(ctx, asked)? {
            Reply::Change {
                change,
                source_head,
                target_head,
                reviews,
                ..
            } => {
                let following = next(&reviews.next);
                let reviews: Vec<Value> = reviews
                    .items
                    .iter()
                    .map(|review| {
                        json!({
                            "author": principal(ctx, &review.author),
                            "verdict": format!("{:?}", review.draft.verdict),
                            "body": review.draft.body,
                        })
                    })
                    .collect();
                let value = json!({
                    "number": change.n,
                    "title": change.title,
                    "body": change.body,
                    "state": state_name(change.state),
                    "author": principal(ctx, &change.author),
                    "from": spelled(&change.from),
                    "into": String::from_utf8_lossy(&change.into),
                    "source_head": source_head,
                    "target_head": target_head,
                    "merged_as": change.merge_oid,
                    "reviews": reviews,
                });
                Ok(window.reply(value, following, args.whole.unwrap_or(false))?)
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Change", &other)),
        }
    }
}

struct Walk<'a> {
    prefix: &'a str,
    after: Option<&'a str>,
    limit: usize,
    found: Vec<(String, EntryKind, String)>,
    more: bool,
}

fn walked(ctx: &QueryCtx, repo: &str, at: &str, dir: &str, walk: &mut Walk) -> Result<(), Error> {
    for (name, kind, id) in listed(ctx, repo, at, dir)? {
        if walk.more {
            return Ok(());
        }
        let path = match dir {
            "" => name,
            dir => format!("{dir}/{name}"),
        };
        let matches = path.starts_with(walk.prefix);
        let inside = kind == EntryKind::Directory
            && (matches || walk.prefix.starts_with(&format!("{path}/")));
        if let Some(after) = walk.after {
            if path == after {
                walk.after = None;
            } else if !after.starts_with(&format!("{path}/")) {
                continue;
            }
        } else if matches {
            if walk.found.len() == walk.limit {
                walk.more = true;
                return Ok(());
            }
            walk.found.push((path.clone(), kind, id));
        }
        if inside {
            walked(ctx, repo, at, &path, walk)?;
        }
    }
    Ok(())
}

fn under_prefix<'a>(
    ctx: &QueryCtx,
    repo: &str,
    at: &str,
    prefix: &'a str,
    after: Option<&'a str>,
    limit: usize,
) -> Result<Walk<'a>, Error> {
    let prefix = prefix.trim_start_matches('/');
    let dir = prefix.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut walk = Walk {
        prefix,
        after,
        limit,
        found: Vec::new(),
        more: false,
    };
    match walked(ctx, repo, at, dir, &mut walk) {
        Err(missing) if missing.code == ::program::code::NOT_FOUND => match walk.found.is_empty() {
            true => Ok(walk),
            false => Err(missing),
        },
        walked => walked.map(|()| walk),
    }
}

fn find_resumed(cursor: &Option<String>) -> Result<Option<(String, String)>, Error> {
    let Some(after) = page(cursor)?.after else {
        return Ok(None);
    };
    let unread = || invalid("a forge_find cursor is the `next` of a forge_find page");
    let text = String::from_utf8(after).map_err(|_| unread())?;
    let (commit, path) = text.split_once('\0').ok_or_else(unread)?;
    if !is_oid(commit) {
        return Err(unread());
    }
    Ok(Some((commit.to_owned(), path.to_owned())))
}

fn kind_name(kind: EntryKind) -> String {
    format!("{kind:?}").to_lowercase()
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct FindArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub prefix: Option<String>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

pub(crate) struct Find;

impl Find {
    pub(crate) fn run(ctx: &QueryCtx, args: FindArgs) -> Result<Value, Error> {
        let (at, after) = match find_resumed(&args.cursor)? {
            Some((commit, path)) => (commit, Some(path)),
            None => {
                let rev = chosen(ctx, &args.repo, &args.rev)?;
                (commit_of(ctx, &args.repo, rev)?, None)
            }
        };
        let limit = args.limit.unwrap_or(LISTED);
        if limit == 0 {
            return Err(invalid("a limit is a number of entries from 1"));
        }
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        let prefix = args.prefix.unwrap_or_default();
        let walk = under_prefix(ctx, &args.repo, &at, &prefix, after.as_deref(), limit)?;
        let resume = match (walk.more, walk.found.last()) {
            (true, Some((path, _, _))) => Some(format!("{at}\0{path}").into_bytes()),
            _ => None,
        };
        let entries: Vec<Value> = walk
            .found
            .into_iter()
            .map(|(path, kind, id)| json!({ "path": path, "kind": kind_name(kind), "id": id }))
            .collect();
        Ok(json!({ "commit": at, "entries": entries, "next": next(&resume) }))
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct GrepArgs {
    pub repo: String,
    pub rev: Option<String>,
    pub pattern: Option<String>,
    pub patterns: Option<Vec<String>>,
    pub ignore_case: Option<bool>,
    pub prefix: Option<String>,
    pub glob: Option<String>,
    pub exclude: Option<String>,
    pub mode: Option<Mode>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

pub(crate) struct Grep;

const GREP_BYTES: u64 = ::files::CHUNK_SIZE;

#[derive(Clone, Copy)]
struct Place {
    offset: u64,
    line: Option<u64>,
}

const START: Place = Place {
    offset: 0,
    line: Some(1),
};

struct Resume {
    commit: String,
    path: String,
    place: Place,
}

fn resumed(cursor: &Option<String>) -> Result<Option<Resume>, Error> {
    let Some(after) = page(cursor)?.after else {
        return Ok(None);
    };
    let unread = || invalid("a forge_grep cursor is the `next` of a forge_grep page");
    let text = String::from_utf8(after).map_err(|_| unread())?;
    let parts: Vec<&str> = text.split('\0').collect();
    let [commit, path, offset, line] = parts[..] else {
        return Err(unread());
    };
    if !is_oid(commit) {
        return Err(unread());
    }
    let line = match line {
        "" => None,
        line => Some(line.parse().map_err(|_| unread())?),
    };
    let offset = offset.parse().map_err(|_| unread())?;
    Ok(Some(Resume {
        commit: commit.into(),
        path: path.into(),
        place: Place { offset, line },
    }))
}

fn cursor(commit: &str, path: &str, place: Place) -> Vec<u8> {
    let line = place.line.map(|line| line.to_string()).unwrap_or_default();
    format!("{commit}\0{path}\0{}\0{line}", place.offset).into_bytes()
}

impl Grep {
    pub(crate) fn run(ctx: &QueryCtx, args: GrepArgs) -> Result<Value, Error> {
        let sought = sought("forge_grep", args.pattern, args.patterns, args.ignore_case)?;
        let resume = resumed(&args.cursor)?;
        let limit = answers(args.limit)?;
        let at = match &resume {
            Some(resume) => resume.commit.clone(),
            None => {
                let rev = chosen(ctx, &args.repo, &args.rev)?;
                commit_of(ctx, &args.repo, rev)?
            }
        };
        let prefix = args.prefix.unwrap_or_default();
        let prefix = prefix.trim_start_matches('/');
        let dir = prefix.rsplit_once('/').map_or("", |(dir, _)| dir);
        let spans = text_reads::grep::Spans::new(&sought.patterns, sought.fold);
        let kept = spans.kept();
        let mut search = Search {
            ctx,
            repo: &args.repo,
            at: &at,
            prefix,
            glob: args.glob.as_deref(),
            exclude: args.exclude.as_deref(),
            spans,
            kept,
            sought: &sought,
            mode: args.mode.unwrap_or_default(),
            limit,
            counted: 0,
            from: resume.map(|resume| (resume.path, resume.place)),
            served: None,
            read: 0,
            hits: Vec::new(),
            skipped: 0,
            next: None,
            named: false,
        };
        let top = match listed(ctx, &args.repo, &at, dir) {
            Err(missing) if missing.code == ::program::code::NOT_FOUND => Vec::new(),
            listing => listing?,
        };
        search.entries(dir, top)?;
        let unnamed = search.from.is_none() && !search.named && !prefix.is_empty();
        if unnamed {
            let rev = args.rev.as_deref().unwrap_or(&at);
            return Err(not_found(format!("no such path at {rev}: {prefix}")));
        }
        let key = match search.mode {
            Mode::Lines => "hits",
            Mode::Files | Mode::Count => "files",
        };
        let mut answer = json!({
            "commit": at,
            "skipped": search.skipped,
            "next": next(&search.next),
        });
        answer[key] = Value::Array(search.hits);
        Ok(answer)
    }
}

fn globbed(pattern: &str, path: &str) -> bool {
    let named = match pattern.contains('/') {
        true => path,
        false => path.rsplit('/').next().unwrap_or(path),
    };
    let pattern: Vec<char> = pattern.chars().collect();
    let named: Vec<char> = named.chars().collect();
    wild(&pattern, &named)
}

fn wild(pattern: &[char], text: &[char]) -> bool {
    match pattern {
        [] => text.is_empty(),
        ['*', '*', rest @ ..] => {
            let rest = rest.strip_prefix(&['/']).unwrap_or(rest);
            let starts = |at: usize| at == 0 || text[at - 1] == '/';
            rest.is_empty() || (0..=text.len()).any(|at| starts(at) && wild(rest, &text[at..]))
        }
        ['*', rest @ ..] => {
            let run = text.iter().position(|&c| c == '/').unwrap_or(text.len());
            (0..=run).any(|at| wild(rest, &text[at..]))
        }
        ['?', rest @ ..] => {
            matches!(text.split_first(), Some((&c, tail)) if c != '/' && wild(rest, tail))
        }
        [c, rest @ ..] => {
            matches!(text.split_first(), Some((first, tail)) if first == c && wild(rest, tail))
        }
    }
}

struct Search<'a> {
    ctx: &'a QueryCtx,
    repo: &'a str,
    at: &'a str,
    prefix: &'a str,
    glob: Option<&'a str>,
    exclude: Option<&'a str>,
    spans: text_reads::grep::Spans<(Option<u64>, u64)>,
    kept: usize,
    sought: &'a Sought,
    mode: Mode,
    limit: usize,
    counted: u64,
    from: Option<(String, Place)>,
    served: Option<u64>,
    read: u64,
    hits: Vec<Value>,
    skipped: u64,
    next: Option<Vec<u8>>,
    named: bool,
}

impl Search<'_> {
    fn entries(
        &mut self,
        dir: &str,
        entries: Vec<(String, EntryKind, String)>,
    ) -> Result<(), Error> {
        for (name, kind, id) in entries {
            if self.next.is_some() {
                return Ok(());
            }
            let path = match dir {
                "" => name,
                dir => format!("{dir}/{name}"),
            };
            let matches = path.starts_with(self.prefix);
            self.named |= matches;
            match kind {
                EntryKind::File | EntryKind::Executable if matches && self.wanted(&path) => {
                    if let Some(from) = self.start_of(&path) {
                        self.file(&path, &id, from)?;
                    }
                }
                EntryKind::Directory => {
                    let inside = matches || self.prefix.starts_with(&format!("{path}/"));
                    let skipped = matches && self.excluded(&path);
                    let descends = inside && !skipped && self.reaches(&path);
                    if descends {
                        let below = listed(self.ctx, self.repo, self.at, &path)?;
                        self.entries(&path, below)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn wanted(&self, path: &str) -> bool {
        self.glob.is_none_or(|glob| globbed(glob, path)) && !self.excluded(path)
    }

    fn excluded(&self, path: &str) -> bool {
        self.exclude.is_some_and(|exclude| globbed(exclude, path))
    }

    fn start_of(&self, path: &str) -> Option<Place> {
        let Some((after, place)) = &self.from else {
            return Some(START);
        };
        match path.cmp(after.as_str()) {
            Ordering::Less => None,
            Ordering::Equal => Some(*place),
            Ordering::Greater => Some(START),
        }
    }

    fn reaches(&self, dir: &str) -> bool {
        let Some((after, _)) = &self.from else {
            return true;
        };
        let inside = format!("{dir}/");
        after.starts_with(&inside) || inside.as_str() > after.as_str()
    }

    fn stops_at(&mut self, path: &str, place: Place) -> bool {
        let moved = match &self.from {
            Some((after, from)) if after == path => place.offset > from.offset,
            _ => true,
        };
        let spent = self.read >= GREP_BYTES && moved;
        if spent {
            self.next = Some(cursor(self.at, path, place));
        }
        self.next.is_some()
    }

    fn file(&mut self, path: &str, id: &str, from: Place) -> Result<(), Error> {
        if self.stops_at(path, from) {
            return Ok(());
        }
        let blob = blob_of(self.ctx, self.repo, id, None)?;
        match blob.content {
            Content::Text => {
                self.read += blob.size;
                let start = (from.offset as usize).min(blob.bytes.len());
                let mut place = from;
                for piece in blob.bytes[start..].split_inclusive(|byte| *byte == b'\n') {
                    if self.settled() {
                        break;
                    }
                    let text = String::from_utf8_lossy(piece);
                    let text = text.strip_suffix('\n').unwrap_or(&text);
                    let text = text.strip_suffix('\r').unwrap_or(text);
                    self.hit(path, place.line, place.offset, text);
                    place.offset += piece.len() as u64;
                    place.line = place.line.map(|n| n + 1);
                }
                self.flush(path);
            }
            Content::Oversize => self.ranges(path, id, blob.size, from)?,
            Content::Binary | Content::Gitlink => {
                self.read += blob.size;
                self.skipped += 1;
            }
        }
        self.close(path);
        Ok(())
    }

    fn ranges(&mut self, path: &str, id: &str, size: u64, from: Place) -> Result<(), Error> {
        let most = match self.served {
            Some(most) => most,
            None => served(self.ctx, self.repo)?,
        };
        self.served = Some(most);
        let mut carried: Vec<u8> = Vec::new();
        let mut recent: VecDeque<Place> = VecDeque::new();
        let Place {
            offset: mut start,
            mut line,
        } = from;
        let mut at = from.offset;
        while at < size && !self.settled() {
            let partial = Place {
                offset: start,
                line,
            };
            let resume = recent.front().copied().unwrap_or(partial);
            if self.stops_at(path, resume) {
                return Ok(());
            }
            let range = crate::ByteRange {
                offset: at,
                len: most,
            };
            let part = blob_of(self.ctx, self.repo, id, Some(range))?;
            if part.range.len == 0 {
                break;
            }
            self.read += part.range.len;
            at += part.range.len;
            if part.content != Content::Text {
                self.skipped += 1;
                carried.clear();
                recent.clear();
                self.flush(path);
                (start, line) = (at, None);
                continue;
            }
            carried.extend(part.bytes);
            let whole = match carried.iter().rposition(|byte| *byte == b'\n') {
                _ if at >= size => carried.len(),
                Some(last) => last + 1,
                None => continue,
            };
            let rest = carried.split_off(whole);
            for piece in carried.split_inclusive(|byte| *byte == b'\n') {
                if self.settled() {
                    break;
                }
                if self.kept > 0 {
                    recent.push_back(Place {
                        offset: start,
                        line,
                    });
                    if recent.len() > self.kept {
                        recent.pop_front();
                    }
                }
                let text = String::from_utf8_lossy(piece);
                let text = text.strip_suffix('\n').unwrap_or(&text);
                self.hit(path, line, start, text.strip_suffix('\r').unwrap_or(text));
                start += piece.len() as u64;
                line = line.map(|n| n + 1);
            }
            carried = rest;
        }
        self.flush(path);
        Ok(())
    }

    fn hit(&mut self, path: &str, line: Option<u64>, offset: u64, text: &str) {
        let found = self.spans.line((line, offset), text);
        self.record(path, found);
    }

    fn flush(&mut self, path: &str) {
        let found = self.spans.gap();
        self.record(path, found);
    }

    fn record(&mut self, path: &str, found: Vec<text_reads::grep::Match<(Option<u64>, u64)>>) {
        let mut prev = None;
        for each in found {
            if self.next.is_some() {
                return;
            }
            let (line, offset) = each.at;
            let full = match self.mode {
                Mode::Lines => self.hits.len() >= self.limit && prev != Some(each.at),
                Mode::Files | Mode::Count => self.counted == 0 && self.hits.len() >= self.limit,
            };
            if full {
                self.next = Some(cursor(self.at, path, Place { offset, line }));
                return;
            }
            prev = Some(each.at);
            match self.mode {
                Mode::Lines => {
                    let mut hit = self.sought.shown(path, line, &each.text, &each.patterns);
                    if line.is_none() {
                        hit["offset"] = json!(offset);
                    }
                    self.hits.push(hit);
                }
                Mode::Files | Mode::Count => self.counted += 1,
            }
        }
    }

    fn settled(&self) -> bool {
        self.next.is_some() || (self.mode == Mode::Files && self.counted > 0)
    }

    fn close(&mut self, path: &str) {
        if self.counted > 0 {
            let hits = (self.mode == Mode::Count).then_some(self.counted);
            self.hits.push(matched(path.to_owned(), hits));
            self.counted = 0;
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum ToolQuery {
    Repos(ReposArgs),
    Log(LogArgs),
    Tree(TreeArgs),
    Read(ReadArgs),
    Find(FindArgs),
    Grep(GrepArgs),
    Changes(ChangesArgs),
    Change(ChangeArgs),
}

pub(crate) fn answer(ctx: &QueryCtx, query: ToolQuery) -> Result<Value, Error> {
    match query {
        ToolQuery::Repos(args) => Repos::run(ctx, args),
        ToolQuery::Log(args) => Log::run(ctx, args),
        ToolQuery::Tree(args) => Tree::run(ctx, args),
        ToolQuery::Read(args) => Read::run(ctx, args),
        ToolQuery::Find(args) => Find::run(ctx, args),
        ToolQuery::Grep(args) => Grep::run(ctx, args),
        ToolQuery::Changes(args) => Changes::run(ctx, args),
        ToolQuery::Change(args) => Change::run(ctx, args),
    }
}
