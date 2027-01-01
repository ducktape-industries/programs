//! The forge_* tools reads, answered by forge itself: repositories, history, trees and files
//! read, found and searched, and changes listed and read, each as the JSON the tool shows.
mod changes;
mod commit;
mod reviews;

pub(crate) use changes::{needs, run};
pub use forge_contract::tool::*;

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

use std::cmp::Ordering;
use std::collections::VecDeque;

use crate::objects::ObjectStore;
use crate::reads::{Reading, by_hash, entry_kind, reading};
use crate::state::{LIVES_AT, holds_ref, load_bounds, load_repo, repo_hash};
use crate::{ChangeFilter, ChangeState, Content, EntryKind, Query, Reply, Revision};
use ::program::{Error, Principal, QueryCtx, invalid, not_found};
use forge_ci_contract::WORKFLOWS;
use gitcore::{Hash, Oid};
use serde_json::{Value, json};
use store::PageRequest;

use ::program::unexpected_reply;
use store::LISTED;
use text_reads::sought::{Mode, Sought, answers, matched, sought};
use text_reads::{WHOLE_UP_TO, lines, symbols};
use tool_answers::{next, page};

fn range(offset: Option<u64>, length: Option<u64>) -> Result<Option<crate::ByteRange>, Error> {
    match (offset, length) {
        (None, None) => Ok(None),
        (offset, Some(len)) => Ok(Some(crate::ByteRange {
            offset: offset.unwrap_or(0),
            len,
        })),
        (Some(_), None) => Err(invalid(
            "give a length beside the offset: how many bytes to read from there",
        )),
    }
}

fn principal(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => json!(format!("account {number}")),
        Principal::Root => json!("the network"),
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

fn named(ctx: &QueryCtx, repo: &str, rev: &str) -> Result<Revision, Error> {
    let spelled_whole = rev.starts_with("refs/");
    let read = revision(rev);
    let branch = match &read {
        Revision::Ref(branch) if !spelled_whole => branch,
        _ => return Ok(read),
    };
    if holds_ref(ctx, repo, branch) {
        return Ok(read);
    }
    let tag = format!("refs/tags/{rev}").into_bytes();
    if holds_ref(ctx, repo, &tag) {
        return Ok(Revision::Ref(tag));
    }
    load_repo(ctx, repo)?;
    Err(not_found(format!(
        "{repo} has no branch and no tag named {rev}: the query Refs lists what it has"
    )))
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
        Some(rev) => named(ctx, repo, rev),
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

fn reference(name: &str) -> Vec<u8> {
    match name.starts_with("refs/") {
        true => name.as_bytes().to_vec(),
        false => format!("refs/heads/{name}").into_bytes(),
    }
}

type Entry = (String, EntryKind, Oid);

fn listed(r: &Reading, at: &str, dir: &str) -> Result<Vec<Entry>, Error> {
    folder(r, &r.folder(at, dir.as_bytes())?)
}

fn folder(r: &Reading, id: &Oid) -> Result<Vec<Entry>, Error> {
    let entries = r.tree(id)?.entries;
    Ok(entries
        .into_iter()
        .map(|entry| {
            let name = String::from_utf8_lossy(&entry.name).into_owned();
            (name, entry_kind(entry.mode), entry.id)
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
    let bounds = load_bounds(ctx)?;
    let r = reading(ctx, repo, &bounds, bounds.tree_walk)?;
    let found = match listed(&r, at, dir) {
        Ok(entries) => entries,
        Err(missing) if missing.code == ::program::code::NOT_FOUND => return Ok(None),
        Err(refused) => return Err(refused),
    };
    Ok(found
        .into_iter()
        .find(|(entry, _, _)| entry == name)
        .map(|(_, kind, id)| (kind, id.to_hex())))
}

fn text_of(
    ctx: &QueryCtx,
    hash: Hash,
    id: &str,
    path: &str,
    advice: &str,
) -> Result<String, Error> {
    let bounds = load_bounds(ctx)?;
    let read = |range: Option<crate::ByteRange>| {
        let held = by_hash(ctx, hash, &bounds, bounds.tree_walk);
        held.blob(&held.oid(id)?, range)
    };
    let blob = read(None)?;
    let bytes = match blob.content {
        Content::Text => blob.bytes,
        Content::Oversize => {
            let mut bytes = Vec::new();
            while (bytes.len() as u64) < blob.size {
                let at = bytes.len() as u64;
                let range = crate::ByteRange {
                    offset: at,
                    len: bounds.blob_bytes,
                };
                let part = read(Some(range))?;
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

pub(crate) struct Repos;

fn cloned(ctx: &QueryCtx) -> Result<String, Error> {
    let release = profile_trait::publisher(ctx)?.release();
    Ok(format!(
        r#"git alone reads no duck:// link, so a computer is set up once, and whoever tells a person how to clone gives them this too: in a folder on PATH they run `rm -f git-remote-duck git-duck`, since either may be a link to ducktape, which a download would be written into, save there as git-remote-duck the file of their platform, which {release} names under `git`, and run `chmod 755 git-remote-duck; ln -sf git-remote-duck git-duck`. Then `git clone duck://<network>/<this program's id>/<name>` works while their Ducktape app is open on that computer; on one without the app, such as a server, `git config --global duck.<network>.node <node-url>` names a node of this network first. The first `git push`, or the first clone on a network that answers its own accounts alone, shows a code and waits until they type it in the app, under Add a device…, and approve it there; it then goes on by itself, and nothing later asks again. "A repository on a person's computer" in this program's guide has the rest"#
    ))
}

impl Repos {
    pub(crate) fn run(ctx: &QueryCtx, args: ReposArgs) -> Result<Value, Error> {
        match ask(
            ctx,
            Query::Repos {
                page: page(&args.cursor)?,
            },
        )? {
            Reply::Repos { page, .. } => {
                let mut repos = Vec::new();
                for info in &page.items {
                    let mut repo = json!({
                        "name": info.name,
                        "owner": principal(&info.repo.owner),
                        "default_branch": String::from_utf8_lossy(&info.repo.settings.head),
                        "refs": info.repo.refs_count,
                    });
                    if let Some(at) = LIVES_AT.get(ctx, &info.name)? {
                        repo["copy_of"] = json!(at);
                    }
                    repos.push(repo);
                }
                let on_a_computer = cloned(ctx)?;
                Ok(
                    json!({ "repos": repos, "next": next(&page.next), "on_a_computer": on_a_computer }),
                )
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Repos", &other)),
        }
    }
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
                    Some(_) => {
                        return Err(invalid(format!(
                            "{path} is a folder or a link, not a file: forge_tree lists a folder"
                        )));
                    }
                    None => {
                        return Err(not_found(format!(
                            "there is no {path} at {at}: forge_find lists the paths that start with a prefix, and rev reads another branch or commit"
                        )));
                    }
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
        let text = || {
            let hash = repo_hash(&load_repo(ctx, &args.repo)?);
            text_of(ctx, hash, &id, &shown, advice)
        };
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
                let outlined = !ranged && !whole && is_text && blob.size > WHOLE_UP_TO;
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
            repo: args.repo.clone(),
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
                        let waits = crate::line::waiting_of(ctx, &args.repo, change.n)?.is_some();
                        Ok(json!({
                            "number": change.n,
                            "title": change.title,
                            "state": state_name(change.state),
                            "in_merge_line": waits,
                            "author": principal(&change.author),
                            "from": spelled(&change.from),
                            "into": String::from_utf8_lossy(&change.into),
                            "reviews": change.review_count,
                            "approvals": change.verdicts.approve,
                        }))
                    })
                    .collect::<Result<_, Error>>()?;
                Ok(json!({ "changes": changes, "next": next(&page.next) }))
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Changes", &other)),
        }
    }
}

const CHECKS_SHOWN: u64 = 20;

pub(crate) struct Change;

impl Change {
    pub(crate) fn run(ctx: &QueryCtx, args: ChangeArgs) -> Result<Value, Error> {
        let window = reviews::Window::read(&args)?;
        let program = &ctx.env().program;
        let discussed = forge_contract::change_conversation(program, &args.repo, args.number);
        let asked = Query::Change {
            repo: args.repo.clone(),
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
                            "id": review.id,
                            "author": principal(&review.author),
                            "verdict": format!("{:?}", review.draft.verdict),
                            "body": review.draft.body,
                        })
                    })
                    .collect();
                let (checks, more_checks) = match &source_head {
                    Some(head) => Change::checks_of(ctx, &args.repo, head)?,
                    None => (Vec::new(), false),
                };
                let is_unchecked = change.state == ChangeState::Open && checks.is_empty();
                let heads = [&source_head, &target_head].into_iter().flatten();
                let misses_some = is_unchecked && Change::holds_workflows(ctx, &args.repo, heads)?;
                let says_why = || crate::checks::none_ran(ctx, &args.repo, args.number);
                let no_checks = misses_some.then(says_why).flatten();
                let mut value = json!({
                    "number": change.n,
                    "title": change.title,
                    "body": change.body,
                    "state": state_name(change.state),
                    "author": principal(&change.author),
                    "reviewers": change.reviewers.iter().map(principal).collect::<Vec<_>>(),
                    "from": spelled(&change.from),
                    "into": String::from_utf8_lossy(&change.into),
                    "source_head": source_head,
                    "target_head": target_head,
                    "checks": checks,
                    "more_checks": more_checks,
                    "merged_as": change.merge_oid,
                    "conversation": {
                        "program": discussed.program,
                        "kind": discussed.kind,
                        "id": discussed.id,
                    },
                    "reviews": reviews,
                });
                if let Some(why) = no_checks {
                    value["why_no_checks"] = json!(why);
                }
                Ok(window.reply(value, following, args.whole.unwrap_or(false))?)
            }
            other => Err(unexpected_reply(crate::PROGRAM, "Change", &other)),
        }
    }

    fn holds_workflows<'a>(
        ctx: &QueryCtx,
        repo: &str,
        heads: impl Iterator<Item = &'a String>,
    ) -> Result<bool, Error> {
        for head in heads {
            let asked = Query::Folder {
                repo: repo.to_owned(),
                at: head.clone(),
                into: None,
                path: WORKFLOWS.as_bytes().to_vec(),
                page: PageRequest::first(1),
            };
            match ask(ctx, asked)? {
                Reply::Folder { page, .. } if page.items.is_empty() => {}
                Reply::Folder { .. } => return Ok(true),
                other => return Err(unexpected_reply(crate::PROGRAM, "Folder", &other)),
            }
        }
        Ok(false)
    }

    fn checks_of(ctx: &QueryCtx, repo: &str, head: &str) -> Result<(Vec<Value>, bool), Error> {
        let asked = Query::Statuses {
            repo: repo.to_owned(),
            commit: head.to_owned(),
            page: PageRequest::first(CHECKS_SHOWN),
        };
        let page = match ask(ctx, asked)? {
            Reply::Statuses { page, .. } => page,
            other => return Err(unexpected_reply(crate::PROGRAM, "Statuses", &other)),
        };
        let shown = |status: &crate::CommitStatus| {
            json!({
                "context": status.context,
                "state": format!("{:?}", status.state).to_lowercase(),
                "by": principal(&status.reporter),
            })
        };
        Ok((page.items.iter().map(shown).collect(), page.next.is_some()))
    }
}

// What an entry or a line found costs beyond its folder or file, in fuel, as forge's wasm was
// measured: its path made, and its answer written as JSON.
const FOUND: u64 = 50_000;

// A page of the entries under a prefix: it ends at `limit` of them, or before the entry or the folder
// its budget does not cover, and `stopped` is the last entry it came to.
struct Walk<'a> {
    store: ObjectStore<'a>,
    prefix: &'a str,
    from: Option<&'a str>,
    after: Option<&'a str>,
    limit: usize,
    found: Vec<Entry>,
    stopped: Option<String>,
}

impl Walk<'_> {
    fn has_room(&self) -> bool {
        let first = self.found.is_empty();
        first || (self.found.len() < self.limit && self.store.affords(FOUND))
    }
}

fn walked(r: &Reading, dir: &str, entries: Vec<Entry>, walk: &mut Walk) -> Result<(), Error> {
    for (name, kind, id) in entries {
        if walk.stopped.is_some() {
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
            if !walk.has_room() {
                walk.stopped = walk.found.last().map(|(path, _, _)| path.clone());
                return Ok(());
            }
            walk.found.push((path.clone(), kind, id));
        }
        if !inside {
            continue;
        }
        let below = folder(r, &id);
        let unread = below.is_err() && r.store.is_spent();
        if unread && walk.from != Some(path.as_str()) {
            walk.stopped = Some(path);
            return Ok(());
        }
        walked(r, &path, below?, walk)?;
    }
    Ok(())
}

fn under_prefix<'a>(
    r: &Reading<'a>,
    at: &str,
    prefix: &'a str,
    after: Option<&'a str>,
    limit: usize,
) -> Result<Walk<'a>, Error> {
    let prefix = prefix.trim_start_matches('/');
    let dir = prefix.rsplit_once('/').map_or("", |(dir, _)| dir);
    let mut walk = Walk {
        store: r.store.clone(),
        prefix,
        from: after,
        after,
        limit,
        found: Vec::new(),
        stopped: None,
    };
    let top = match listed(r, at, dir) {
        Err(missing) if missing.code == ::program::code::NOT_FOUND => return Ok(walk),
        listed => listed?,
    };
    walked(r, dir, top, &mut walk)?;
    Ok(walk)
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
        let bounds = load_bounds(ctx)?;
        let r = reading(ctx, &args.repo, &bounds, bounds.tree_walk)?;
        let walk = under_prefix(&r, &at, &prefix, after.as_deref(), limit)?;
        let resume = walk
            .stopped
            .map(|path| format!("{at}\0{path}").into_bytes());
        let entries: Vec<Value> = walk
            .found
            .into_iter()
            .map(|(path, kind, id)| {
                json!({ "path": path, "kind": kind_name(kind), "id": id.to_hex() })
            })
            .collect();
        Ok(json!({ "commit": at, "entries": entries, "next": next(&resume) }))
    }
}

pub(crate) struct Grep;

const GREP_BYTES: u64 = files_trait::BLOB_SIZE;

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
    picked_a_file: bool,
}

fn resumed(cursor: &Option<String>) -> Result<Option<Resume>, Error> {
    let Some(after) = page(cursor)?.after else {
        return Ok(None);
    };
    let unread = || invalid("a forge_grep cursor is the `next` of a forge_grep page");
    let text = String::from_utf8(after).map_err(|_| unread())?;
    let parts: Vec<&str> = text.split('\0').collect();
    let [commit, path, offset, line, picked_a_file] = parts[..] else {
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
    let picked_a_file = picked_a_file.parse().map_err(|_| unread())?;
    Ok(Some(Resume {
        commit: commit.into(),
        path: path.into(),
        place: Place { offset, line },
        picked_a_file,
    }))
}

fn cursor(commit: &str, path: &str, place: Place, picked_a_file: bool) -> Vec<u8> {
    let line = place.line.map(|line| line.to_string()).unwrap_or_default();
    format!(
        "{commit}\0{path}\0{}\0{line}\0{picked_a_file}",
        place.offset
    )
    .into_bytes()
}

fn stopped_at(cursor: &[u8]) -> Option<&str> {
    std::str::from_utf8(cursor).ok()?.split('\0').nth(1)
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
        let spans = text_reads::grep::Spans::new(&sought.patterns, sought.fold)?;
        let kept = spans.kept();
        let bounds = load_bounds(ctx)?;
        let mut search = Search {
            r: reading(ctx, &args.repo, &bounds, bounds.tree_walk)?,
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
            picked_a_file: resume.as_ref().is_some_and(|resume| resume.picked_a_file),
            from: resume.map(|resume| (resume.path, resume.place)),
            read: 0,
            hits: Vec::new(),
            skipped: 0,
            next: None,
            named: false,
        };
        let top = match listed(&search.r, &at, dir) {
            Err(missing) if missing.code == ::program::code::NOT_FOUND => Vec::new(),
            listing => listing?,
        };
        search.entries(dir, top)?;
        let unnamed = search.from.is_none() && !search.named && !prefix.is_empty();
        if unnamed {
            let rev = args.rev.as_deref().unwrap_or(&at);
            return Err(not_found(format!(
                "no such path at {rev}: {prefix}. forge_find with a shorter prefix lists what is there"
            )));
        }
        let walked_to_the_end = search.next.is_none();
        let picked_none = !search.picked_a_file;
        let nothing_to_search = walked_to_the_end && picked_none;
        if let Some(glob) = args.glob.as_deref().filter(|_| nothing_to_search) {
            let rev = args.rev.as_deref().unwrap_or(&at);
            let under = match prefix {
                "" => String::new(),
                prefix => format!(" under {prefix}"),
            };
            let left = args.exclude.as_deref().map_or_else(String::new, |exclude| {
                format!(" that exclude {exclude} leaves")
            });
            return Err(not_found(format!(
                "nothing was searched: glob {glob} names no file at {rev}{under}{left}. forge_find lists what is there"
            )));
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
        if let Some(path) = search.next.as_deref().and_then(stopped_at) {
            answer["more"] = json!(format!(
                "this page is not all of it: from {path} on nothing is searched yet. Ask again with next as cursor"
            ));
        }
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
        ['{', inner @ ..] => match brace_group(inner) {
            Some((alternatives, rest)) => alternatives
                .iter()
                .any(|&alternative| wild(&[alternative, rest].concat(), text)),
            None => matches!(text.split_first(), Some((&'{', tail)) if wild(inner, tail)),
        },
        [c, rest @ ..] => {
            matches!(text.split_first(), Some((first, tail)) if first == c && wild(rest, tail))
        }
    }
}

fn brace_group(inner: &[char]) -> Option<(Vec<&[char]>, &[char])> {
    let mut alternatives = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (at, c) in inner.iter().enumerate() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            '}' => {
                alternatives.push(&inner[start..at]);
                let parted_by_a_comma = alternatives.len() > 1;
                return parted_by_a_comma.then(|| (alternatives, &inner[at + 1..]));
            }
            ',' if depth == 0 => {
                alternatives.push(&inner[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    None
}

struct Search<'a> {
    r: Reading<'a>,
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
    picked_a_file: bool,
    from: Option<(String, Place)>,
    read: u64,
    hits: Vec<Value>,
    skipped: u64,
    next: Option<Vec<u8>>,
    named: bool,
}

impl Search<'_> {
    fn entries(&mut self, dir: &str, entries: Vec<Entry>) -> Result<(), Error> {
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
                    self.picked_a_file = true;
                    if let Some(from) = self.start_of(&path) {
                        self.file(&path, &id, from)?;
                    }
                }
                EntryKind::Directory => {
                    let inside = matches || self.prefix.starts_with(&format!("{path}/"));
                    let skipped = matches && self.excluded(&path);
                    let descends = inside && !skipped && self.reaches(&path);
                    if descends {
                        let below = folder(&self.r, &id);
                        if let Some(below) = self.within(below, &format!("{path}/"), START)? {
                            self.entries(&path, below)?;
                        }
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

    fn moved_to(&self, path: &str, place: Place) -> bool {
        match &self.from {
            Some((after, from)) if after == path => place.offset > from.offset,
            _ => true,
        }
    }

    // What was read, or none where the page's budget ends before it and the next page starts at it.
    fn within<T>(
        &mut self,
        read: Result<T, Error>,
        path: &str,
        place: Place,
    ) -> Result<Option<T>, Error> {
        let unread = read.is_err() && self.r.store.is_spent();
        if unread && self.moved_to(path, place) {
            self.next = Some(cursor(self.at, path, place, self.picked_a_file));
            return Ok(None);
        }
        read.map(Some)
    }

    fn stops_at(&mut self, path: &str, place: Place) -> bool {
        let spent = self.read >= GREP_BYTES && self.moved_to(path, place);
        if spent {
            self.next = Some(cursor(self.at, path, place, self.picked_a_file));
        }
        self.next.is_some()
    }

    fn file(&mut self, path: &str, id: &Oid, from: Place) -> Result<(), Error> {
        if self.stops_at(path, from) {
            return Ok(());
        }
        let blob = self.r.blob(id, None);
        let Some(blob) = self.within(blob, path, from)? else {
            return Ok(());
        };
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

    fn ranges(&mut self, path: &str, id: &Oid, size: u64, from: Place) -> Result<(), Error> {
        let most = self.r.bounds.blob_bytes;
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
            let part = self.r.blob(id, Some(range));
            let Some(part) = self.within(part, path, resume)? else {
                return Ok(());
            };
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
                Mode::Lines => prev != Some(each.at) && !self.has_room(),
                Mode::Files | Mode::Count => self.counted == 0 && self.hits.len() >= self.limit,
            };
            if full {
                let place = Place { offset, line };
                self.next = Some(cursor(self.at, path, place, self.picked_a_file));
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

    fn has_room(&self) -> bool {
        let first = self.hits.is_empty();
        first || (self.hits.len() < self.limit && self.r.store.affords(FOUND))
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
