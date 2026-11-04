//! Tools over `files`, the network's filesystem: reads at the head or at a snapshot, and
//! commits the agent makes, which files allows where it allows the agent's account or harness.
//! `edit.rs` is `files_edit`. `stat`, `read_all` and `beneath` serve it, `forge_commit` and pictures.
mod diff;
mod edit;

pub(crate) use diff::Diff;
pub(crate) use edit::Edit;

use std::borrow::Cow;
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, HashKind, QueryCtx, invalid};
use abi::role::identity::AccountNumber;
use files::{Change, Content, EntryInfo, Fold, Node, Ownership, Party, Query, Reply};
use serde::Deserialize;
use serde_json::{Value, json};
use store::PageRequest;

use super::{
    LISTED, ReadTool, Run, Seat, Tool, blob, cursor_schema, lines, next, object, page, principal,
    unexpected,
};

fn named_snapshot(text: &str) -> Result<BlobId, Error> {
    let digest: [u8; 32] = design::unhex(text)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| invalid("a snapshot is 64 hex digits"))?;
    Ok(BlobId::Sha256(digest))
}

pub(super) fn snapshot(text: &Option<String>) -> Result<Option<BlobId>, Error> {
    text.as_deref().map(named_snapshot).transpose()
}

pub(super) fn snapshot_schema() -> Value {
    json!({ "type": "string", "description": "a snapshot id (64 hex digits) to read at; omitted, the newest" })
}

fn limited(cursor: &Option<String>, limit: Option<u64>) -> Result<PageRequest, Error> {
    let limit = limit.unwrap_or(LISTED);
    if limit == 0 {
        return Err(invalid("a limit is a number of entries from 1"));
    }
    Ok(PageRequest {
        limit: Some(limit),
        ..page(cursor)?
    })
}

fn limit_schema(what: &str) -> Value {
    json!({ "type": "integer", "minimum": 1, "description": format!("at most this many {what}; {LISTED} if omitted") })
}

fn ask(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    ctx.query(files::PROGRAM, &query)
}

// The snapshot `at` names, or files' newest while none is named; `None` while files holds
// nothing yet.
pub(crate) fn resolved(ctx: &QueryCtx, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    if at.is_some() {
        return Ok(at);
    }
    match ask(ctx, Query::Head)? {
        Reply::Head(head) => Ok(head.map(|row| row.id)),
        other => Err(unexpected(files::PROGRAM, "Head", &other)),
    }
}

// What is at `path` in the snapshot `at`, or `None` while nothing is.
pub(crate) fn stat(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Option<EntryInfo>, Error> {
    let asked = Query::Stat {
        path: path.into(),
        at: at.cloned(),
    };
    match ask(ctx, asked)? {
        Reply::Stat { entry, .. } => Ok(entry),
        other => Err(unexpected(files::PROGRAM, "Stat", &other)),
    }
}

// Every byte of the file at `path` in the snapshot `at`: files answers a read as far as it
// serves at once, and the next read goes on from there to the file's end.
pub(crate) fn read_all(ctx: &QueryCtx, path: &str, at: Option<&BlobId>) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    loop {
        let asked = Query::Read {
            path: path.into(),
            at: at.cloned(),
            offset: bytes.len() as u64,
            len: u64::MAX,
        };
        let Reply::Contents(contents) = ask(ctx, asked)? else {
            return Err(invalid("files answered a read with something else"));
        };
        if !contents.eof && contents.bytes.is_empty() {
            return Err(invalid(format!(
                "files answered no bytes of {path} at offset {} before its end",
                bytes.len()
            )));
        }
        bytes.extend(contents.bytes);
        if contents.eof {
            return Ok(bytes);
        }
    }
}

// Every entry whose path starts with `prefix` in the snapshot `at`, every page of them.
pub(crate) fn beneath(
    ctx: &QueryCtx,
    prefix: &str,
    at: Option<&BlobId>,
) -> Result<Vec<EntryInfo>, Error> {
    let mut entries = Vec::new();
    let mut request = PageRequest::every();
    loop {
        let asked = Query::Find {
            prefix: prefix.into(),
            at: at.cloned(),
            page: request,
        };
        let listed = match ask(ctx, asked)? {
            Reply::Listing {
                entries: listed, ..
            } => listed,
            other => return Err(unexpected(files::PROGRAM, "Find", &other)),
        };
        entries.extend(listed.items);
        let Some(after) = listed.next else {
            return Ok(entries);
        };
        request = PageRequest {
            after: Some(after),
            ..PageRequest::every()
        };
    }
}

fn entry(entry: &EntryInfo) -> Value {
    let mut value = json!({ "path": entry.path, "kind": entry.node.kind() });
    match &entry.node {
        Node::File { size, exec, .. } => {
            value["size"] = json!(size);
            value["executable"] = json!(exec);
        }
        Node::Dir { entries, .. } => value["entries"] = json!(entries),
        Node::Symlink { target } => value["target"] = json!(target),
    }
    if !entry.meta.is_empty() {
        value["meta"] = json!(entry.meta);
    }
    value
}

fn listing(snapshot: Option<BlobId>, entries: &files::PageResponse<EntryInfo>) -> Value {
    json!({
        "snapshot": snapshot.as_ref().map(blob),
        "entries": entries.items.iter().map(entry).collect::<Vec<_>>(),
        "next": next(&entries.next),
    })
}

#[derive(Deserialize)]
pub(crate) struct ListArgs {
    path: String,
    snapshot: Option<String>,
    cursor: Option<String>,
    limit: Option<u64>,
}

pub(crate) struct List;

impl Tool for List {
    const NAME: &'static str = "files_list";
    const DESCRIPTION: &'static str = "List a directory of the network's shared filesystem: each entry's path, kind and size. Paths are absolute: / holds /home and /shared. A page holds limit entries (20 if omitted), and `next` reads on.";
    type Args = ListArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute directory path, like /shared" },
                "snapshot": snapshot_schema(),
                "cursor": cursor_schema(),
                "limit": limit_schema("entries"),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: ListArgs) -> Result<Run, Error> {
        let query = Query::List {
            path: args.path,
            at: snapshot(&args.snapshot)?,
            page: limited(&args.cursor, args.limit)?,
        };
        match ask(ctx, query)? {
            Reply::Listing { snapshot, entries } => Ok(Run::Done(listing(snapshot, &entries))),
            other => Err(unexpected(files::PROGRAM, "List", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ReadArgs {
    path: String,
    snapshot: Option<String>,
    offset: Option<u64>,
    length: Option<u64>,
    lines: Option<(u64, u64)>,
    heading: Option<String>,
    whole: Option<bool>,
}

fn by_lines(
    ctx: &QueryCtx,
    path: &str,
    at: Option<BlobId>,
    pick: impl FnOnce(&str) -> Result<lines::Picked, Error>,
) -> Result<Value, Error> {
    let at = resolved(ctx, at)?;
    let text = String::from_utf8(read_all(ctx, path, at.as_ref())?).map_err(|_| {
        invalid(format!(
            "{path} is not UTF-8 text: read it by offset and length"
        ))
    })?;
    let picked = pick(&text)?;
    let value = json!({
        "snapshot": at.as_ref().map(blob),
        "size": text.len(),
        "eof": picked.last >= picked.total,
    });
    lines::reply(&text, picked, value)
}

pub(crate) struct Read;

impl ReadTool for Read {
    const NAME: &'static str = "files_read";
    const DESCRIPTION: &'static str = "Read a file of the network's filesystem as text: from an offset, as much as files answers in one read; some of its lines; or the section under a markdown heading. Asked with none of these, a file longer than harness answers whole comes back as its size, line count and outline (a markdown file's headings or a Rust file's items, each with its lines), the answer naming the bound; whole: true reads it whole. `eof` says whether the file goes on, and a read by lines or heading names the lines it answered and how many the file has. The answer names the snapshot it read, which an edit can pass as its base.";
    type Args = ReadArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute file path" },
                "snapshot": snapshot_schema(),
                "offset": { "type": "integer", "minimum": 0, "description": "the first byte to read; 0 if omitted" },
                "length": { "type": "integer", "minimum": 1, "description": "how many bytes; the rest of the file if omitted" },
                "lines": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "minItems": 2, "maxItems": 2, "description": "instead of offset and length: [from, to], counted from 1, both included; replies under 4096 bytes cut long slices at UTF-8 boundaries and report slice_bytes, line_bytes and next_offset for a byte-range continuation" },
                "heading": { "type": "string", "description": "instead of offset and length, or lines: a markdown heading line of the file, like \"## Step 2\"; reads from it to the next heading of its level or a higher one, fenced code skipped" },
                "whole": { "type": "boolean", "description": "read a long file whole rather than its outline; alone, without lines, a heading or a byte range" },
            }),
            &["path"],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: ReadArgs) -> Result<Value, Error> {
        let at = snapshot(&args.snapshot)?;
        let ranged = args.offset.is_some() || args.length.is_some();
        let whole = args.whole.unwrap_or(false);
        let whole_with_a_slice =
            whole && (ranged || args.lines.is_some() || args.heading.is_some());
        if whole_with_a_slice {
            return Err(invalid(
                "whole reads the file whole: give it without lines, a heading or a byte range",
            ));
        }
        match (args.lines, args.heading) {
            (None, None) => {}
            (Some(_), Some(_)) => return Err(invalid("lines or a heading, not both")),
            _ if ranged => return Err(invalid("lines or a heading, or a byte range, not both")),
            (Some((from, to)), None) => {
                return by_lines(ctx, &args.path, at, |text| lines::range(text, from, to));
            }
            (None, Some(heading)) => {
                return by_lines(ctx, &args.path, at, |text| lines::section(text, &heading));
            }
        }
        let query = Query::Read {
            path: args.path.clone(),
            at,
            offset: args.offset.unwrap_or(0),
            len: args.length.unwrap_or(u64::MAX),
        };
        let Reply::Contents(contents) = ask(ctx, query)? else {
            return Err(invalid("files answered a read with something else"));
        };
        let outlined = !ranged && !whole && contents.size > super::WHOLE_UP_TO;
        if outlined {
            let bytes = if contents.eof {
                contents.bytes.clone()
            } else {
                read_all(ctx, &args.path, Some(&contents.snapshot))?
            };
            if let Ok(text) = String::from_utf8(bytes) {
                let slices = "by lines, by heading, or by offset and length";
                let mut value = lines::outline(&text, lines::Outline::of(Some(&args.path)), slices);
                value["snapshot"] = json!(blob(&contents.snapshot));
                value["size"] = json!(contents.size);
                return Ok(value);
            }
        }
        let mut value = json!({
            "snapshot": blob(&contents.snapshot),
            "size": contents.size,
            "offset": contents.offset,
            "eof": contents.eof,
        });
        match String::from_utf8(contents.bytes) {
            Ok(text) => value["text"] = json!(text),
            Err(bytes) => value["binary_bytes"] = json!(bytes.into_bytes().len()),
        }
        Ok(value)
    }
}

#[derive(Deserialize)]
pub(crate) struct FindArgs {
    prefix: String,
    snapshot: Option<String>,
    cursor: Option<String>,
    limit: Option<u64>,
}

pub(crate) struct Find;

impl ReadTool for Find {
    const NAME: &'static str = "files_find";
    const DESCRIPTION: &'static str = "Find every file and directory of the network's filesystem whose path starts with a prefix, in path order. A page holds limit entries (20 if omitted), and `next` reads on.";
    type Args = FindArgs;

    fn schema() -> Value {
        object(
            json!({
                "prefix": { "type": "string", "description": "a path prefix, like /shared/notes/" },
                "snapshot": snapshot_schema(),
                "cursor": cursor_schema(),
                "limit": limit_schema("entries"),
            }),
            &["prefix"],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: FindArgs) -> Result<Value, Error> {
        let query = Query::Find {
            prefix: args.prefix,
            at: snapshot(&args.snapshot)?,
            page: limited(&args.cursor, args.limit)?,
        };
        match ask(ctx, query)? {
            Reply::Listing { snapshot, entries } => Ok(listing(snapshot, &entries)),
            other => Err(unexpected(files::PROGRAM, "Find", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct GrepArgs {
    pattern: Option<String>,
    patterns: Option<Vec<String>>,
    ignore_case: Option<bool>,
    prefix: Option<String>,
    snapshot: Option<String>,
    mode: Option<Mode>,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(super) struct Sought {
    pub(super) patterns: Vec<String>,
    pub(super) fold: Fold,
    pub(super) named: bool,
}

pub(super) fn sought(
    tool: &str,
    pattern: Option<String>,
    patterns: Option<Vec<String>>,
    ignore_case: Option<bool>,
) -> Result<Sought, Error> {
    let named = patterns.is_some();
    let patterns: Vec<String> = pattern
        .into_iter()
        .chain(patterns.into_iter().flatten())
        .collect();
    if patterns.is_empty() {
        return Err(invalid(format!("{tool} looks for a pattern or patterns")));
    }
    if patterns.iter().any(String::is_empty) {
        return Err(invalid(format!(
            "{tool} looks for a pattern that is not empty"
        )));
    }
    let fold = match ignore_case.unwrap_or(false) {
        true => Fold::Ascii,
        false => Fold::Exact,
    };
    Ok(Sought {
        patterns,
        fold,
        named,
    })
}

pub(super) fn named(patterns: &[String], indices: &[u32]) -> Value {
    let names: Vec<&String> = indices
        .iter()
        .filter_map(|index| patterns.get(*index as usize))
        .collect();
    json!(names)
}

pub(super) fn patterns_schema() -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "description": "instead of pattern or beside it: several literal texts to find in one read; each hit then names the ones its line holds" })
}

pub(super) fn ignore_case_schema() -> Value {
    json!({ "type": "boolean", "description": "match ASCII letters in either case, A-Z as a-z; every other character matches only as written; false if omitted" })
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    #[default]
    Files,
    Count,
    Lines,
}

pub(super) const LINE_BYTES: usize = 500;

pub(super) fn mode_schema() -> Value {
    json!({ "type": "string", "enum": ["files", "count", "lines"], "description": format!("files: each path holding a hit, once (the default); count: each such path with its number of hits; lines: each matching line with its path and line number, one longer than {LINE_BYTES} bytes cut to the {LINE_BYTES} from its first match, line_bytes then naming its length") })
}

pub(super) fn grep_limit_schema() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": format!("at most this many answers a page: paths in files and count, lines in lines; {LISTED} if omitted") })
}

pub(super) fn answers(limit: Option<u64>) -> Result<usize, Error> {
    match limit.unwrap_or(LISTED) {
        0 => Err(invalid("a limit is a number of answers from 1")),
        limit => Ok(usize::try_from(limit).unwrap_or(usize::MAX)),
    }
}

pub(super) fn matched(path: String, hits: Option<u64>) -> Value {
    match hits {
        Some(hits) => json!({ "path": path, "hits": hits }),
        None => json!(path),
    }
}

impl Sought {
    pub(super) fn shown(&self, path: &str, line: Option<u64>, text: &str, held: &[u32]) -> Value {
        let mut hit = json!({ "path": path, "line": line, "text": self.cut(text) });
        if text.len() > LINE_BYTES {
            hit["line_bytes"] = json!(text.len());
        }
        if self.named {
            hit["patterns"] = named(&self.patterns, held);
        }
        hit
    }

    fn cut<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if text.len() <= LINE_BYTES {
            return Cow::Borrowed(text);
        }
        let seen = match self.fold {
            Fold::Exact => Cow::Borrowed(text),
            Fold::Ascii => Cow::Owned(text.to_ascii_lowercase()),
        };
        let first = self
            .patterns
            .iter()
            .filter_map(|pattern| match self.fold {
                Fold::Exact => seen.find(pattern.as_str()),
                Fold::Ascii => seen.find(&pattern.to_ascii_lowercase()),
            })
            .min()
            .unwrap_or(0);
        let start = floor(text, first);
        let end = floor(text, start + LINE_BYTES);
        let before = if start > 0 { "…" } else { "" };
        let after = if end < text.len() { "…" } else { "" };
        Cow::Owned(format!("{before}{}{after}", &text[start..end]))
    }
}

fn floor(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

pub(crate) struct Grep;

impl ReadTool for Grep {
    const NAME: &'static str = "files_grep";
    const DESCRIPTION: &'static str = "Search the text of the network's files for literal strings, in path order. mode picks the answer: files (the default) each path holding a hit, once; count each such path with its number of hits; lines each matching line with its path and line number, one longer than 500 bytes cut to the 500 from its first match, line_bytes then naming its length. A page holds at most limit answers (20 if omitted). Give pattern, or patterns to find several in one read (each line then names the ones it holds), and ignore_case to match ASCII letters in either case. A pattern holding newlines matches across lines (CRLF counts as one newline): its hit is the line it starts on, with every line it spans. It reads the files under prefix, at most 1 MiB of them a page, so a page may hold few answers or none and still have next: go on with cursor while next is there. A file a page ends inside is counted on each page that reads part of it. A narrow prefix reads less.";
    type Args = GrepArgs;

    fn schema() -> Value {
        object(
            json!({
                "pattern": { "type": "string", "description": "the literal text to find; a newline in it matches across lines" },
                "patterns": patterns_schema(),
                "ignore_case": ignore_case_schema(),
                "prefix": { "type": "string", "description": "search only paths starting with this; / if omitted" },
                "snapshot": snapshot_schema(),
                "mode": mode_schema(),
                "limit": grep_limit_schema(),
                "cursor": cursor_schema(),
            }),
            &[],
        )
    }

    fn read(ctx: &QueryCtx, _: &Seat, args: GrepArgs) -> Result<Value, Error> {
        let sought = sought(Self::NAME, args.pattern, args.patterns, args.ignore_case)?;
        let prefix = args.prefix.unwrap_or_else(|| "/".into());
        let at = snapshot(&args.snapshot)?;
        let page = limited(&args.cursor, args.limit)?;
        let (patterns, fold) = (sought.patterns.clone(), sought.fold);
        let mode = args.mode.unwrap_or_default();
        let other = || invalid("files answered a grep with something else");
        let (snapshot, key, answers, more) = match mode {
            Mode::Lines => {
                let query = Query::GrepAny {
                    patterns,
                    fold,
                    prefix,
                    at,
                    page,
                };
                let Reply::Found { snapshot, hits } = ask(ctx, query)? else {
                    return Err(other());
                };
                let lines = hits
                    .items
                    .iter()
                    .map(|hit| sought.shown(&hit.path, Some(hit.line), &hit.text, &hit.patterns))
                    .collect();
                (snapshot, "hits", lines, hits.next)
            }
            Mode::Files | Mode::Count => {
                let query = Query::GrepFiles {
                    patterns,
                    fold,
                    prefix,
                    at,
                    count: mode == Mode::Count,
                    page,
                };
                let Reply::Matched { snapshot, files } = ask(ctx, query)? else {
                    return Err(other());
                };
                let paths = files
                    .items
                    .into_iter()
                    .map(|file| matched(file.path, file.hits))
                    .collect();
                (snapshot, "files", paths, files.next)
            }
        };
        let mut answer = json!({
            "snapshot": snapshot.as_ref().map(blob),
            "next": next(&more),
        });
        answer[key] = Value::Array(answers);
        Ok(answer)
    }
}

#[derive(Deserialize)]
pub(crate) struct HistoryArgs {
    cursor: Option<String>,
    limit: Option<u64>,
}

pub(crate) struct History;

impl Tool for History {
    const NAME: &'static str = "files_history";
    const DESCRIPTION: &'static str = "The filesystem's snapshots, newest first: who committed each, when, and its message. A page holds limit snapshots (20 if omitted), and `next` reads on.";
    type Args = HistoryArgs;

    fn schema() -> Value {
        object(
            json!({ "cursor": cursor_schema(), "limit": limit_schema("snapshots") }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, _: &Seat, args: HistoryArgs) -> Result<Run, Error> {
        let Reply::History(rows) = ask(
            ctx,
            Query::History {
                page: limited(&args.cursor, args.limit)?,
            },
        )?
        else {
            return Err(invalid("files answered history with something else"));
        };
        let snapshots: Vec<Value> = rows
            .items
            .iter()
            .map(|row| {
                json!({
                    "snapshot": blob(&row.id),
                    "seq": row.seq,
                    "author": principal(ctx, &row.author),
                    "height": row.height,
                    "message": row.message,
                })
            })
            .collect();
        Ok(Run::Done(
            json!({ "snapshots": snapshots, "next": next(&rows.next) }),
        ))
    }
}

// One files commit of `changes` on `base`, already resolved: files refuses it as stale if a
// path it touches changed since.
fn commit(seat: &Seat, base: Option<BlobId>, message: Option<String>, changes: Vec<Change>) -> Run {
    Run::Write(vec![committing(seat, base, message, changes)])
}

fn committing(
    seat: &Seat,
    base: Option<BlobId>,
    message: Option<String>,
    changes: Vec<Change>,
) -> super::Write {
    let message =
        message.unwrap_or_else(|| format!("harness thread {} call {}", seat.thread, seat.call));
    let op = files::Op::Commit {
        base,
        message,
        changes,
    };
    super::Write {
        target: files::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn list_set(ctx: &ExecCtx, path: String, list: Option<WriteList>) -> Option<super::Write> {
    let checker = ::program::access_checker(&ctx.env().roles)?.clone();
    let set = access::Op::Set {
        program: files::PROGRAM.into(),
        key: path,
        list: list.map(Ownership::from),
    };
    Some(super::Write {
        target: checker,
        payload: abi::encode(&set),
        rollback: false,
    })
}

fn writers(list: &WriteList) -> ownership::Writers {
    match list {
        WriteList::Creator => ownership::Writers::Owner,
        WriteList::Listed { accounts, programs } => ownership::Writers::Listed(
            accounts
                .iter()
                .map(|number| ownership::Party::Account(*number))
                .chain(programs.iter().cloned().map(ownership::Party::Program))
                .collect(),
        ),
        WriteList::Anyone => ownership::Writers::Anyone,
    }
}

fn guarded_at(ctx: &ExecCtx, path: &str) -> Result<bool, Error> {
    match ask(ctx, Query::Guarded { path: path.into() })? {
        Reply::Guarded(nearest) => Ok(nearest.as_deref() == Some(path)),
        other => Err(unexpected(files::PROGRAM, "Guarded", &other)),
    }
}

fn policy_with(
    ctx: &ExecCtx,
    owner: &ownership::Party,
    write: &ownership::Writers,
) -> Result<Option<ownership::PolicyId>, Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut page = PageRequest::every();
    loop {
        let asked = ownership::Query::Policies {
            owner: owner.clone(),
            page,
        };
        let policies = match ctx.query(role.clone(), &asked)? {
            ownership::Reply::Policies(policies) => policies,
            other => return Err(unexpected(&role, "Policies", &other)),
        };
        let same = |policy: &&ownership::Policy| {
            policy.write == *write && !policy.retired && policy.switched_to.is_none()
        };
        if let Some(policy) = policies.items.iter().find(same) {
            return Ok(Some(policy.id));
        }
        let Some(after) = policies.next else {
            return Ok(None);
        };
        page = PageRequest {
            after: Some(after),
            ..PageRequest::every()
        };
    }
}

fn owned(ctx: &ExecCtx, op: &ownership::Op) -> Result<super::Write, Error> {
    Ok(super::Write {
        target: ctx.env().role(abi::role::OWNERSHIP)?.clone(),
        payload: abi::encode(op),
        rollback: false,
    })
}

fn relinked(ctx: &ExecCtx, path: &str, policy: ownership::PolicyId) -> Result<super::Write, Error> {
    let relink = ownership::Op::Relink {
        program: files::PROGRAM.into(),
        key: files::guard_key(path),
        policy,
    };
    owned(ctx, &relink)
}

fn answered(writes: Vec<super::Write>, answer: Value) -> Run {
    Run::Read {
        writes,
        read: Box::new(move |_: &[u8]| Ok(answer)),
    }
}

fn set_list(
    ctx: &ExecCtx,
    agent: AccountNumber,
    path: String,
    list: Option<WriteList>,
    answer: Value,
) -> Result<Run, Error> {
    let write = list.as_ref().map(writers);
    let guarded = guarded_at(ctx, &path)?;
    let mut writes: Vec<super::Write> = list_set(ctx, path.clone(), list).into_iter().collect();
    let files_op = |op: files::Op| super::Write {
        target: files::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    };
    let Some(write) = write else {
        if guarded {
            writes.push(files_op(files::Op::Unguard { path }));
        }
        if writes.is_empty() {
            return Ok(Run::Done(answer));
        }
        return Ok(answered(writes, answer));
    };
    if !guarded {
        writes.push(files_op(files::Op::Guard { path: path.clone() }));
    }
    if let Some(policy) = policy_with(ctx, &ownership::Party::Account(agent), &write)? {
        writes.push(relinked(ctx, &path, policy)?);
        return Ok(answered(writes, answer));
    }
    let create = ownership::Op::Create {
        name: path.clone(),
        write,
    };
    writes.push(owned(ctx, &create)?);
    let then = move |ctx: &ExecCtx, output: &[u8]| {
        let policy =
            abi::decode::<ownership::PolicyId>(output).map_err(::program::kernel::error_from)?;
        Ok(answered(vec![relinked(ctx, &path, policy)?], answer))
    };
    Ok(Run::Then {
        writes,
        then: Box::new(then),
    })
}

fn committed(output: &[u8]) -> Result<Value, Error> {
    Ok(match abi::decode::<BlobId>(output) {
        Ok(snapshot) => json!({ "snapshot": blob(&snapshot) }),
        Err(_) => json!({ "ok": true }),
    })
}

fn base_schema() -> Value {
    json!({ "type": "string", "description": "the snapshot your edit is based on, from a read; the edit is refused if a path it touches changed since. Omitted, it applies over the newest" })
}

fn message_schema() -> Value {
    json!({ "type": "string", "description": "the commit message" })
}

#[derive(Deserialize)]
pub(crate) struct WriteArgs {
    path: String,
    content: String,
    executable: Option<bool>,
    write: Option<WriteList>,
    base: Option<String>,
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "who", rename_all = "snake_case")]
pub(crate) enum WriteList {
    Creator,
    Listed {
        #[serde(default)]
        accounts: Vec<u64>,
        #[serde(default)]
        programs: Vec<String>,
    },
    Anyone,
}

impl From<WriteList> for Ownership {
    fn from(list: WriteList) -> Ownership {
        match list {
            WriteList::Creator => Ownership::Owner,
            WriteList::Listed { accounts, programs } => Ownership::Listed(
                accounts
                    .into_iter()
                    .map(Party::Account)
                    .chain(programs.into_iter().map(Party::Program))
                    .collect(),
            ),
            WriteList::Anyone => Ownership::Anyone,
        }
    }
}

fn write_list_schema() -> Value {
    json!({
        "type": "object",
        "description": "who may write the path and everything beneath it that sets no list of its own",
        "properties": {
            "who": {
                "type": "string",
                "enum": ["creator", "listed", "anyone"],
                "description": "creator: its owner alone; listed: its owner and the accounts and programs listed; anyone: everyone"
            },
            "accounts": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "with listed: account numbers that may write it" },
            "programs": { "type": "array", "items": { "type": "string" }, "description": "with listed: programs, by id, whose writes may change it, whatever account they act as" },
        },
        "required": ["who"],
    })
}

pub(crate) struct Write;

#[derive(Deserialize)]
pub(crate) struct SetListArgs {
    path: String,
    write: Option<WriteList>,
}

pub(crate) struct SetList;

impl Tool for SetList {
    const NAME: &'static str = "files_set_list";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Set who may write a path of the network's filesystem and everything beneath it that keeps no guard of its own, or clear it with no `write`. Only the path's owner sets it: the account that made it, or for /home/<name> the account named so. It guards the path in files and links the guard to a policy of yours in the ownership program with those writers (one is made if you have none), and, while a program fills the network's access role, sets the same write list there, since that program gates files too.";
    const WRITES: bool = true;
    type Args = SetListArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute path" },
                "write": write_list_schema(),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: SetListArgs) -> Result<Run, Error> {
        let answer = match args.write {
            Some(_) => json!({ "write": "set" }),
            None => json!({ "write": "cleared" }),
        };
        set_list(ctx, seat.agent, args.path, args.write, answer)
    }
}

/// `bytes` as `files` keeps a file's: `chunk` blobs this program puts,
/// which the commit names; its bytes never ride in the commit.
pub(crate) fn chunked(ctx: &ExecCtx, bytes: &[u8]) -> Result<Content, Error> {
    let chunks = bytes
        .chunks(files::CHUNK_SIZE as usize)
        .map(|chunk| ctx.blob_put(HashKind::Sha256, files::CHUNK, chunk))
        .collect::<Result<_, _>>()?;
    Ok(Content::Chunks {
        size: bytes.len() as u64,
        chunks,
    })
}

impl Tool for Write {
    const NAME: &'static str = "files_write";
    const DESCRIPTION: &'static str = "Write a text file to the network's filesystem, creating its directories, in one commit. A file already there keeps its meta, and its mode unless executable is given; files_edit changes part of a file without re-sending the rest. Anyone writes a path that no write list covers; where the path or a folder above it carries a write list, the nearest list decides: its owner alone, its owner and the accounts and programs it lists, or anyone. A program on a list allows that program's own writes; an agent's write harness carries is the agent's alone. A refusal names the list and whom it allows. /home, /shared and each /home/<name> folder itself are the network's; write inside them. Give write to set who may write the path in the same call, as files_set_list does: the file is written first, then its guard and list are set, so a refusal there fails the call with the file already written.";
    const WRITES: bool = true;
    type Args = WriteArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute file path" },
                "content": { "type": "string", "description": "the whole file" },
                "executable": { "type": "boolean", "description": "whether the file is executable; omitted, a file already there keeps its mode and a new one is not" },
                "write": write_list_schema(),
                "base": base_schema(),
                "message": message_schema(),
            }),
            &["path", "content"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: WriteArgs) -> Result<Run, Error> {
        let base = resolved(ctx, snapshot(&args.base)?)?;
        let (exec, meta) = match stat(ctx, &args.path, None)? {
            Some(EntryInfo {
                node: Node::File { exec, .. },
                meta,
                ..
            }) => (args.executable.unwrap_or(exec), meta),
            _ => (args.executable.unwrap_or(false), BTreeMap::new()),
        };
        let content = chunked(ctx, args.content.as_bytes())?;
        let path = args.path.clone();
        let put = Change::Put {
            path: args.path,
            exec,
            meta,
            content,
        };
        let commit = committing(seat, base, args.message, vec![put]);
        let Some(list) = args.write else {
            return Ok(Run::Write(vec![commit]));
        };
        let agent = seat.agent;
        let then = move |ctx: &ExecCtx, output: &[u8]| {
            let mut answer = committed(output)?;
            answer["write"] = json!("set");
            set_list(ctx, agent, path, Some(list), answer)
        };
        Ok(Run::Then {
            writes: vec![commit],
            then: Box::new(then),
        })
    }

    fn render(output: &[u8]) -> Result<Value, Error> {
        committed(output)
    }
}

#[derive(Deserialize)]
pub(crate) struct RemoveArgs {
    path: String,
    base: Option<String>,
    message: Option<String>,
}

pub(crate) struct Remove;

impl Tool for Remove {
    const NAME: &'static str = "files_remove";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Remove a file or a whole directory from the network's filesystem, in one commit. Anyone removes a path that no write list covers; a write list on the path or a folder above it decides otherwise, the nearest list first.";
    const WRITES: bool = true;
    type Args = RemoveArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string" },
                "base": base_schema(),
                "message": message_schema(),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: RemoveArgs) -> Result<Run, Error> {
        let base = resolved(ctx, snapshot(&args.base)?)?;
        let change = Change::Remove { path: args.path };
        Ok(commit(seat, base, args.message, vec![change]))
    }

    fn render(output: &[u8]) -> Result<Value, Error> {
        committed(output)
    }
}

#[derive(Deserialize)]
pub(crate) struct MoveArgs {
    from: String,
    to: String,
    base: Option<String>,
    message: Option<String>,
}

pub(crate) struct Move;

impl Tool for Move {
    const NAME: &'static str = "files_move";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Move or rename a file or directory of the network's filesystem, in one commit. The destination must not exist. Anyone writes a path that no write list covers; a write list on either path or a folder above it decides otherwise, the nearest list first. A moved path keeps its creator and its list.";
    const WRITES: bool = true;
    type Args = MoveArgs;

    fn schema() -> Value {
        object(
            json!({
                "from": { "type": "string" },
                "to": { "type": "string" },
                "base": base_schema(),
                "message": message_schema(),
            }),
            &["from", "to"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: MoveArgs) -> Result<Run, Error> {
        let base = resolved(ctx, snapshot(&args.base)?)?;
        let change = Change::Move {
            from: args.from,
            to: args.to,
        };
        Ok(commit(seat, base, args.message, vec![change]))
    }

    fn render(output: &[u8]) -> Result<Value, Error> {
        committed(output)
    }
}
