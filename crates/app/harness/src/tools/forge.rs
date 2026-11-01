//! Tools over `forge`, the network's git server: repositories, history, trees and files read,
//! found and searched, the commits the agent pushes (`commit.rs`) and the changes it opens,
//! comments on and closes (`changes.rs`).
mod changes;
mod commit;
mod reviews;

pub(crate) use changes::{ChangeClose, ChangeComment, ChangeOpen};
pub(crate) use commit::Commit;

use std::cmp::Ordering;
use std::collections::VecDeque;

use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found};
use forge::{ChangeFilter, ChangeState, Content, EntryKind, Query, Reply, Revision};
use serde::Deserialize;
use serde_json::{Value, json};
use store::{PageRequest, PageResponse};

use super::files::{
    Mode, Sought, answers, grep_limit_schema, ignore_case_schema, matched, mode_schema,
    patterns_schema, sought,
};
use super::{
    LISTED, ReadTool, Run, Seat, Tool, cursor_schema, lines, next, object, page, principal,
    symbols, unexpected,
};

fn range(offset: Option<u64>, length: Option<u64>) -> Result<Option<forge::ByteRange>, Error> {
    match (offset, length) {
        (None, None) => Ok(None),
        (offset, Some(len)) => Ok(Some(forge::ByteRange {
            offset: offset.unwrap_or(0),
            len,
        })),
        (Some(_), None) => Err(invalid("an offset is read with a length")),
    }
}

fn ask(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    ctx.query(forge::PROGRAM, &query)
}

fn repo_schema() -> Value {
    json!({ "type": "string", "description": "a repository name, as forge_repos lists them" })
}

fn rev_schema() -> Value {
    json!({ "type": "string", "description": "a branch (main), a ref (refs/heads/main) or a commit id; the repository's default branch if omitted" })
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
        other => Err(unexpected(forge::PROGRAM, "Repo", &other)),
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
        other => Err(unexpected(forge::PROGRAM, "Log", &other)),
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
            other => Err(unexpected(forge::PROGRAM, "Tree", &other)),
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
    range: Option<forge::ByteRange>,
) -> Result<forge::BlobView, Error> {
    let asked = Query::Blob {
        repo: repo.into(),
        oid: id.into(),
        range,
    };
    match ask(ctx, asked)? {
        Reply::Blob { blob, .. } => Ok(blob),
        other => Err(unexpected(forge::PROGRAM, "Blob", &other)),
    }
}

fn served(ctx: &QueryCtx, repo: &str) -> Result<u64, Error> {
    match ask(ctx, Query::Repo { repo: repo.into() })? {
        Reply::Repo { bounds, .. } => Ok(bounds.blob_bytes),
        other => Err(unexpected(forge::PROGRAM, "Repo", &other)),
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
                let range = forge::ByteRange {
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

#[derive(Deserialize)]
pub(crate) struct ReposArgs {
    cursor: Option<String>,
}

pub(crate) struct Repos;

impl Tool for Repos {
    const NAME: &'static str = "forge_repos";
    const DESCRIPTION: &'static str =
        "List the network's git repositories: name, owner and default branch.";
    type Args = ReposArgs;

    fn schema() -> Value {
        object(json!({ "cursor": cursor_schema() }), &[])
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: ReposArgs) -> Result<Run, Error> {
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
                Ok(Run::Done(
                    json!({ "repos": repos, "next": next(&page.next) }),
                ))
            }
            other => Err(unexpected(forge::PROGRAM, "Repos", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct LogArgs {
    repo: String,
    rev: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(crate) struct Log;

impl Tool for Log {
    const NAME: &'static str = "forge_log";
    const DESCRIPTION: &'static str = "A repository's commit history from a branch or commit, newest first: id, author, time and summary line.";
    type Args = LogArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "rev": rev_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many commits; as many as forge answers in one page if omitted" },
                "cursor": cursor_schema(),
            }),
            &["repo"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: LogArgs) -> Result<Run, Error> {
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
                Ok(Run::Done(
                    json!({ "tip": tip, "commits": commits, "next": next(&page.next) }),
                ))
            }
            other => Err(unexpected(forge::PROGRAM, "Log", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct TreeArgs {
    repo: String,
    rev: Option<String>,
    path: Option<String>,
    cursor: Option<String>,
}

pub(crate) struct Tree;

impl Tool for Tree {
    const NAME: &'static str = "forge_tree";
    const DESCRIPTION: &'static str = "List a directory of a repository at a branch or commit: each entry's name, object id and kind. forge_read reads a file by its id.";
    type Args = TreeArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "rev": rev_schema(),
                "path": { "type": "string", "description": "a directory inside the repository, like src/; its root if omitted" },
                "cursor": cursor_schema(),
            }),
            &["repo"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: TreeArgs) -> Result<Run, Error> {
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
                Ok(Run::Done(
                    json!({ "commit": at, "entries": entries, "next": next(&page.next) }),
                ))
            }
            other => Err(unexpected(forge::PROGRAM, "Tree", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ReadArgs {
    repo: String,
    id: Option<String>,
    rev: Option<String>,
    path: Option<String>,
    offset: Option<u64>,
    length: Option<u64>,
    lines: Option<(u64, u64)>,
    symbol: Option<String>,
    symbols: Option<bool>,
    heading: Option<String>,
    whole: Option<bool>,
}

pub(crate) struct Read;

impl ReadTool for Read {
    const NAME: &'static str = "forge_read";
    const DESCRIPTION: &'static str = "Read a file of a repository as text, by its path at a branch or commit, or by its object id (from forge_tree): the whole file (one longer than harness answers whole comes back as its size, line count and outline, a Rust file's items or a markdown file's headings with their lines, the answer naming the bound; whole: true reads it whole), some of its lines, one Rust item by name (symbol: a fn, struct, enum, union, trait, type, const, static, mod, macro_rules! or impl, at the top, in an inline mod or in an impl or trait, like main, Config::new or impl Display for Config, generics left out, from its attributes and doc comment to its end; found by a token scan, so an item a macro makes or one inside a fn body is not), the file's Rust items with their lines (symbols), the section a markdown heading opens, or a byte range of it. A name several items share is refused naming each with its lines; a name no item has is refused naming the items whose last part it is, or, when there are none, pointing to symbols. Forge refuses a range longer than it serves at once; a file larger than that reads by lines or by ranges, and as oversize whole. Such a file's range is judged on its own bytes: \"binary in this range\".";
    type Args = ReadArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "path": { "type": "string", "description": "the file's path in the repository, like src/main.rs, read at rev; give this or id" },
                "rev": rev_schema(),
                "id": { "type": "string", "description": "instead of path: the file's object id" },
                "lines": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2, "description": "[from, to], counted from 1, both included; replies under 4096 bytes cut long slices at UTF-8 boundaries and report slice_bytes, line_bytes and next_offset for a byte-range continuation" },
                "offset": { "type": "integer", "minimum": 0, "description": "the first byte to read; give a length with it" },
                "length": { "type": "integer", "minimum": 1, "description": "how many bytes; the whole file if both are omitted" },
                "symbol": { "type": "string", "description": "instead of lines: one Rust item by name, like main, Config::new or impl Display for Config" },
                "symbols": { "type": "boolean", "description": "instead of the text: each Rust item of the file, by the name symbol takes, with its lines" },
                "heading": { "type": "string", "description": "instead of lines: a markdown heading line of the file, like \"## Step 2\"; reads from it to the next heading of its level or a higher one, fenced code skipped" },
                "whole": { "type": "boolean", "description": "read a long file whole rather than its outline; alone, without lines, symbol, symbols, heading or a byte range" },
            }),
            &["repo"],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: ReadArgs) -> Result<Value, Error> {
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
                let outlined = !ranged && !whole && is_text && blob.size > super::WHOLE_UP_TO;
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
            other => Err(unexpected(forge::PROGRAM, "Blob", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ChangesArgs {
    repo: String,
    state: Option<String>,
    cursor: Option<String>,
}

pub(crate) struct Changes;

impl Tool for Changes {
    const NAME: &'static str = "forge_changes";
    const DESCRIPTION: &'static str = "List a repository's changes (proposals to merge one branch into another): number, title, state, author and review counts.";
    type Args = ChangesArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "state": { "type": "string", "enum": ["open", "closed", "merged"] },
                "cursor": cursor_schema(),
            }),
            &["repo"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: ChangesArgs) -> Result<Run, Error> {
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
                Ok(Run::Done(
                    json!({ "changes": changes, "next": next(&page.next) }),
                ))
            }
            other => Err(unexpected(forge::PROGRAM, "Changes", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ChangeArgs {
    repo: String,
    number: u64,
    cursor: Option<String>,
    limit: Option<u64>,
    whole: Option<bool>,
}

pub(crate) struct Change;

impl Tool for Change {
    const NAME: &'static str = "forge_change";
    const DESCRIPTION: &'static str = "Read one change of a repository: its title, description, branches, heads and reviews. Default review history fits the text reply boundary; follow next as cursor, appending partial review body slices by body_offset. whole explicitly returns the full requested review page. A merged change's target_head is the target as the merge found it; merged_as is the commit the merge made.";
    type Args = ChangeArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(), "number": { "type": "integer" },
                "cursor": cursor_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": "review page size, chosen on the first call; normal forge page if omitted" },
                "whole": { "type": "boolean", "description": "return the entire requested review page without the default serialized history boundary" },
            }),
            &["repo", "number"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: ChangeArgs) -> Result<Run, Error> {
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
                Ok(Run::Done(window.reply(
                    value,
                    following,
                    args.whole.unwrap_or(false),
                )?))
            }
            other => Err(unexpected(forge::PROGRAM, "Change", &other)),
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

fn prefix_schema() -> Value {
    json!({ "type": "string", "description": "search only paths starting with this, like crates/app/forge/; the whole repository if omitted" })
}

#[derive(Deserialize)]
pub(crate) struct FindArgs {
    repo: String,
    rev: Option<String>,
    prefix: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(crate) struct Find;

impl ReadTool for Find {
    const NAME: &'static str = "forge_find";
    const DESCRIPTION: &'static str = "Find every file and directory of a repository at a branch or commit whose path starts with a prefix, in path order: each one's path, kind and object id. A page holds limit entries (20 if omitted), and `next` reads on at the same commit. The walk reads each directory it passes through, so a narrow prefix answers a large repository sooner.";
    type Args = FindArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "rev": rev_schema(),
                "prefix": prefix_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": format!("at most this many entries; {LISTED} if omitted") },
                "cursor": cursor_schema(),
            }),
            &["repo"],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: FindArgs) -> Result<Value, Error> {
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

#[derive(Deserialize)]
pub(crate) struct GrepArgs {
    repo: String,
    rev: Option<String>,
    pattern: Option<String>,
    patterns: Option<Vec<String>>,
    ignore_case: Option<bool>,
    prefix: Option<String>,
    glob: Option<String>,
    exclude: Option<String>,
    mode: Option<Mode>,
    limit: Option<u64>,
    cursor: Option<String>,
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

impl ReadTool for Grep {
    const NAME: &'static str = "forge_grep";
    const DESCRIPTION: &'static str = "Search the text files of a repository at a branch or commit for literal strings, in path order. mode picks the answer: files (the default) each path holding a hit, once; count each such path with its number of hits; lines each matching line with its path and line number, one longer than 500 bytes cut to the 500 from its first match, line_bytes then naming its length. A page holds at most limit answers (20 if omitted). Give pattern, or patterns to find several in one read (each line then names the ones it holds), and ignore_case to match ASCII letters in either case. A pattern holding newlines matches across lines (CRLF counts as one newline): its hit is the line it starts on, with every line it spans. A file larger than forge serves in one read is searched a range at a time. Binary files, and a big file's ranges that are binary in themselves, are counted in skipped; a hit after such a range gives its byte offset in place of a line number. It reads the blobs under the prefix, at most 1 MiB of them a page, so a page may hold few answers or none and still have next, and a file a page ends inside is counted on each page that reads part of it: go on with cursor while next is there, and every page reads the commit the first one named. A narrow prefix reads less; a prefix no path starts with is refused. glob and exclude narrow it by path: each is a pattern (`*` any run of characters but /, `**` any run of folders, `?` one character but /) matched against a path's last name when it holds no / and against its whole path in the repository when it does. glob names the files to read, exclude the files and folders to skip; a file either leaves out is not read and counts toward no page.";
    type Args = GrepArgs;

    fn schema() -> Value {
        object(
            json!({
                "repo": repo_schema(),
                "rev": rev_schema(),
                "pattern": { "type": "string", "description": "the literal text to find; a newline in it matches across lines" },
                "patterns": patterns_schema(),
                "ignore_case": ignore_case_schema(),
                "prefix": prefix_schema(),
                "glob": { "type": "string", "description": "read only the files this path pattern names, like *.rs or crates/*/src/**" },
                "exclude": { "type": "string", "description": "skip the files and folders this path pattern names, like *.json or examples" },
                "mode": mode_schema(),
                "limit": grep_limit_schema(),
                "cursor": cursor_schema(),
            }),
            &["repo"],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: GrepArgs) -> Result<Value, Error> {
        let sought = sought(Self::NAME, args.pattern, args.patterns, args.ignore_case)?;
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
        let spans = ::files::grep::Spans::new(&sought.patterns, sought.fold);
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
    spans: ::files::grep::Spans<(Option<u64>, u64)>,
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
            let range = forge::ByteRange {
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

    fn record(&mut self, path: &str, found: Vec<::files::grep::Match<(Option<u64>, u64)>>) {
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
