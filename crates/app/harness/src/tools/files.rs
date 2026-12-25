//! Tools over `files`, the network's filesystem: reads at the head or at a snapshot, and
//! commits the agent makes, which files allows where it allows the agent's account or harness.
//! `edit.rs` is `files_edit`. `stat` and `with_file` serve it, the image tools and `blob_put`.
mod diff;
mod edit;

pub(crate) use diff::Diff;
pub(crate) use edit::Edit;

use std::collections::BTreeMap;

use ::program::{
    BlobId, Error, ExecCtx, HashKind, Principal, QueryCtx, invalid, stale, wrong_state,
};
use files_contract::{Change, Content, EntryInfo, Node, Ownership, Party, Query, Reply};
use identity_contract::AccountNumber;
use serde::Deserialize;
use serde_json::{Value, json};
use store::PageRequest;

use super::{
    LISTED, ReadTool, Run, Seat, Tool, blob, cursor_schema, lines, next, object, page, principal,
    principal_words, unexpected,
};
pub(crate) use files_contract::client::{named_snapshot, snapshot};

pub(crate) fn resolved(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: Option<BlobId>,
) -> Result<Option<BlobId>, Error> {
    crate::readers::read(ctx, agent, files_contract::PROGRAM, |ctx| {
        files_contract::client::resolved(ctx, at)
    })
}

pub(crate) fn stat(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Option<EntryInfo>, Error> {
    crate::readers::read(ctx, agent, files_contract::PROGRAM, |ctx| {
        files_contract::client::stat(ctx, path, at)
    })
}

// a file's bytes, for a tool that answers outside the block; one that runs in a block asks
// `with_files`
pub(crate) fn read_here(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Vec<u8>, Error> {
    crate::readers::read(ctx, agent, files_contract::PROGRAM, |ctx| {
        let (_, bytes) = files_contract::client::read_here(ctx, path, at.copied())?;
        Ok(bytes)
    })
}

// the run the bytes of these files lead to
pub(crate) fn with_files(
    ctx: &ExecCtx,
    agent: AccountNumber,
    files: Vec<(String, Option<BlobId>)>,
    then: impl FnOnce(&ExecCtx, Vec<(BlobId, Vec<u8>)>) -> Result<Run, Error> + 'static,
) -> Result<Run, Error> {
    crate::readers::read(ctx, agent, files_contract::PROGRAM, |_| {
        Ok(Run::Files {
            files,
            then: Box::new(then),
        })
    })
}

pub(crate) fn with_file(
    ctx: &ExecCtx,
    agent: AccountNumber,
    path: String,
    at: Option<BlobId>,
    then: impl FnOnce(&ExecCtx, BlobId, Vec<u8>) -> Result<Run, Error> + 'static,
) -> Result<Run, Error> {
    with_files(ctx, agent, vec![(path, at)], |ctx, files| {
        let (at, bytes) = files
            .into_iter()
            .next()
            .ok_or_else(|| wrong_state("a run that asks for one file goes on with it"))?;
        then(ctx, at, bytes)
    })
}
pub(super) use text_reads::sought::{
    Mode, grep_limit_schema, ignore_case_schema, matched, mode_schema, patterns_schema, sought,
};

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

fn ask(ctx: &QueryCtx, agent: AccountNumber, query: Query) -> Result<Reply, Error> {
    crate::readers::query(ctx, agent, files_contract::PROGRAM, &query)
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

fn listing(snapshot: Option<BlobId>, entries: &files_contract::PageResponse<EntryInfo>) -> Value {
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
    const DOING: &'static str = "browsing files";
    const ICON: &'static str = "folder-open";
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

    fn run(ctx: &ExecCtx, seat: &Seat, args: ListArgs) -> Result<Run, Error> {
        let query = Query::List {
            path: args.path,
            at: snapshot(&args.snapshot)?,
            page: limited(&args.cursor, args.limit)?,
        };
        match ask(ctx, seat.agent, query)? {
            Reply::Listing { snapshot, entries } => Ok(Run::Done(listing(snapshot, &entries))),
            other => Err(unexpected(files_contract::PROGRAM, "List", &other)),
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
    agent: AccountNumber,
    path: &str,
    at: Option<BlobId>,
    pick: impl FnOnce(&str) -> Result<lines::Picked, Error>,
) -> Result<Value, Error> {
    let at = resolved(ctx, agent, at)?;
    let text = String::from_utf8(read_here(ctx, agent, path, at.as_ref())?).map_err(|_| {
        invalid(format!(
            "{path} is not UTF-8 text: open an image or a PDF with image_view, read another file by offset and length"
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
    const DOING: &'static str = "reading a file";
    const ICON: &'static str = "file-text";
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

    fn read(ctx: &QueryCtx, seat: &Seat, args: ReadArgs) -> Result<Value, Error> {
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
                return by_lines(ctx, seat.agent, &args.path, at, |text| {
                    lines::range(text, from, to)
                });
            }
            (None, Some(heading)) => {
                return by_lines(ctx, seat.agent, &args.path, at, |text| {
                    lines::section(text, &heading)
                });
            }
        }
        let query = Query::Read {
            path: args.path.clone(),
            at,
            offset: args.offset.unwrap_or(0),
            len: args.length.unwrap_or(u64::MAX),
        };
        let Reply::Contents(contents) = ask(ctx, seat.agent, query)? else {
            return Err(invalid("files answered a read with something else"));
        };
        let outlined = !ranged && !whole && contents.size > super::WHOLE_UP_TO;
        if outlined {
            let bytes = if contents.eof {
                contents.bytes.clone()
            } else {
                read_here(ctx, seat.agent, &args.path, Some(&contents.snapshot))?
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
            Err(bytes) => {
                let bytes = bytes.into_bytes();
                value["binary_bytes"] = json!(bytes.len());
                let image_view_shows_it =
                    crate::pictures::format(&bytes).is_some() || crate::pictures::is_pdf(&bytes);
                if image_view_shows_it {
                    value["open_with"] = json!("image_view");
                }
            }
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
    const DOING: &'static str = "browsing files";
    const ICON: &'static str = "folder-open";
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

    fn read(ctx: &QueryCtx, seat: &Seat, args: FindArgs) -> Result<Value, Error> {
        let query = Query::Find {
            prefix: args.prefix,
            at: snapshot(&args.snapshot)?,
            page: limited(&args.cursor, args.limit)?,
        };
        match ask(ctx, seat.agent, query)? {
            Reply::Listing { snapshot, entries } => Ok(listing(snapshot, &entries)),
            other => Err(unexpected(files_contract::PROGRAM, "Find", &other)),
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

pub(crate) struct Grep;

impl ReadTool for Grep {
    const NAME: &'static str = "files_grep";
    const DOING: &'static str = "searching files";
    const ICON: &'static str = "search";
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

    fn read(ctx: &QueryCtx, seat: &Seat, args: GrepArgs) -> Result<Value, Error> {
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
                let Reply::Found { snapshot, hits } = ask(ctx, seat.agent, query)? else {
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
                let Reply::Matched { snapshot, files } = ask(ctx, seat.agent, query)? else {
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
    const DOING: &'static str = "browsing files";
    const ICON: &'static str = "folder-open";
    const DESCRIPTION: &'static str = "The filesystem's snapshots, newest first: who committed each, when, and its message. A page holds limit snapshots (20 if omitted), and `next` reads on.";
    type Args = HistoryArgs;

    fn schema() -> Value {
        object(
            json!({ "cursor": cursor_schema(), "limit": limit_schema("snapshots") }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: HistoryArgs) -> Result<Run, Error> {
        let Reply::History(rows) = ask(
            ctx,
            seat.agent,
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
    let op = files_contract::Op::Commit {
        base,
        message,
        changes,
    };
    super::Write {
        target: files_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn list_set(
    ctx: &ExecCtx,
    path: String,
    list: Option<WriteList>,
) -> Result<Option<super::Write>, Error> {
    let Some(checker) = ::program::access_checker(&ctx.env().roles).cloned() else {
        return Ok(None);
    };
    let set = access_contract::Op::Set {
        program: files_contract::PROGRAM.into(),
        key: path,
        list: list.map(Ownership::try_from).transpose()?,
    };
    Ok(Some(super::Write {
        target: checker,
        payload: abi::encode(&set),
        rollback: false,
    }))
}

fn writers(list: &WriteList) -> ownership_contract::Writers {
    match list {
        WriteList::Creator => ownership_contract::Writers::Owner,
        WriteList::Listed(parties) => ownership_contract::Writers::Listed(parties.owned()),
        WriteList::Anyone => ownership_contract::Writers::Anyone,
    }
}

fn guarded_at(ctx: &ExecCtx, agent: AccountNumber, path: &str) -> Result<bool, Error> {
    match ask(ctx, agent, Query::Guarded { path: path.into() })? {
        Reply::Guarded(nearest) => Ok(nearest.as_deref() == Some(path)),
        other => Err(unexpected(files_contract::PROGRAM, "Guarded", &other)),
    }
}

fn policy_with(
    ctx: &ExecCtx,
    owner: &ownership_contract::Party,
    write: &ownership_contract::Writers,
) -> Result<Option<ownership_contract::PolicyId>, Error> {
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let mut page = PageRequest::every();
    loop {
        let asked = ownership_contract::Query::Policies {
            owner: owner.clone(),
            page,
        };
        let policies = match ctx.query(role.clone(), &asked)? {
            ownership_contract::Reply::Policies(policies) => policies,
            other => return Err(unexpected(&role, "Policies", &other)),
        };
        let same = |policy: &&ownership_contract::Policy| {
            policy.write.lets_the_same(write) && !policy.retired && policy.switched_to.is_none()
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

fn owned(ctx: &ExecCtx, op: &ownership_contract::Op) -> Result<super::Write, Error> {
    Ok(super::Write {
        target: ctx.env().role(abi::role::OWNERSHIP)?.clone(),
        payload: abi::encode(op),
        rollback: false,
    })
}

fn relinked(
    ctx: &ExecCtx,
    path: &str,
    policy: ownership_contract::PolicyId,
) -> Result<super::Write, Error> {
    let relink = ownership_contract::Op::Relink {
        program: files_contract::PROGRAM.into(),
        key: files_contract::guard_key(path),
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
    let guarded = guarded_at(ctx, agent, &path)?;
    let mut writes: Vec<super::Write> = list_set(ctx, path.clone(), list)?.into_iter().collect();
    let files_op = |op: files_contract::Op| super::Write {
        target: files_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    };
    let Some(write) = write else {
        if guarded {
            writes.push(files_op(files_contract::Op::Unguard { path }));
        }
        if writes.is_empty() {
            return Ok(Run::Done(answer));
        }
        return Ok(answered(writes, answer));
    };
    if !guarded {
        writes.push(files_op(files_contract::Op::Guard { path: path.clone() }));
    }
    if let Some(policy) = policy_with(ctx, &ownership_contract::Party::Account(agent), &write)? {
        writes.push(relinked(ctx, &path, policy)?);
        return Ok(answered(writes, answer));
    }
    let create = ownership_contract::Op::Create {
        name: path.clone(),
        write,
    };
    writes.push(owned(ctx, &create)?);
    let then = move |ctx: &ExecCtx, output: &[u8]| {
        let policy = abi::decode::<ownership_contract::PolicyId>(output)
            .map_err(::program::kernel::error_from)?;
        Ok(answered(vec![relinked(ctx, &path, policy)?], answer))
    };
    Ok(Run::Then {
        writes,
        then: Box::new(then),
    })
}

// Lets `add` write `path` and stops letting `remove`, on the list as it stands in this block.
fn change_list(
    ctx: &ExecCtx,
    agent: AccountNumber,
    path: String,
    add: Parties,
    remove: Parties,
) -> Result<Run, Error> {
    if !guarded_at(ctx, agent, &path)? {
        return Err(invalid(format!(
            "{path} has no write list of its own to change: give `write` to set one"
        )));
    }
    let role = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let governs = ownership_contract::Query::Effective {
        program: files_contract::PROGRAM.into(),
        key: files_contract::guard_key(&path),
    };
    let governs = match ctx.query(role.clone(), &governs)? {
        ownership_contract::Reply::Policy(policy) => policy,
        other => return Err(unexpected(&role, "Effective", &other)),
    };
    let (come, gone) = (add.owned(), remove.owned());
    let like = match governs {
        Some(policy) => {
            let write = policy.write.amended_for_item(&come, &gone);
            policy_with(ctx, &policy.owner, &write)?
        }
        None => None,
    };
    let mut writes: Vec<super::Write> = Vec::new();
    if let Some(checker) = ::program::access_checker(&ctx.env().roles) {
        let amend = access_contract::Op::Amend {
            program: files_contract::PROGRAM.into(),
            key: path.clone(),
            add: add.in_access()?,
            remove: remove.in_access()?,
        };
        writes.push(super::Write {
            target: checker.clone(),
            payload: abi::encode(&amend),
            rollback: false,
        });
    }
    let amend = ownership_contract::Op::AmendItem {
        program: files_contract::PROGRAM.into(),
        key: files_contract::guard_key(&path),
        name: path,
        add: come,
        remove: gone,
        like,
    };
    writes.push(owned(ctx, &amend)?);
    Ok(answered(writes, json!({ "write": "changed" })))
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
    Listed(Parties),
    Anyone,
}

impl TryFrom<WriteList> for Ownership {
    type Error = Error;

    fn try_from(list: WriteList) -> Result<Ownership, Error> {
        Ok(match list {
            WriteList::Creator => Ownership::Owner,
            WriteList::Listed(parties) => Ownership::Listed(parties.in_access()?),
            WriteList::Anyone => Ownership::Anyone,
        })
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
                "description": "creator: its owner alone; listed: its owner and the accounts, programs and groups listed; anyone: everyone"
            },
            "accounts": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "with listed: account numbers that may write it" },
            "programs": { "type": "array", "items": { "type": "string" }, "description": "with listed: programs, by id, whose writes may change it, whatever account they act as" },
            "groups": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "with listed: ownership's groups, by number, whose members may write it as each is then; ownership create_group makes one" },
        },
        "required": ["who"],
    })
}

pub(crate) struct Write;

fn left_by_the_agent(ctx: &QueryCtx, agent: AccountNumber, path: &str) -> Result<(), Error> {
    let asked = Query::LastChange { path: path.into() };
    let last = match ask(ctx, agent, asked)? {
        Reply::LastChange(last) => last,
        other => return Err(unexpected(files_contract::PROGRAM, "LastChange", &other)),
    };
    let Some(last) = last else {
        return Ok(());
    };
    if last.author == Principal::Account(agent) {
        return Ok(());
    }
    Err(stale(format!(
        "{path} stands as {} left it at block {}, and this write names no base: read it at snapshot {}, then write with that as base",
        principal_words(ctx, &last.author),
        last.height,
        abi::hex(last.id.digest()),
    )))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Parties {
    accounts: Vec<u64>,
    programs: Vec<String>,
    groups: Vec<u64>,
}

impl Parties {
    fn owned(&self) -> Vec<ownership_contract::Party> {
        let accounts = self.accounts.iter().copied();
        let programs = self.programs.iter().cloned();
        let groups = self.groups.iter().copied();
        accounts
            .map(ownership_contract::Party::Account)
            .chain(programs.map(ownership_contract::Party::Program))
            .chain(groups.map(ownership_contract::Party::Group))
            .collect()
    }

    fn in_access(self) -> Result<Vec<Party>, Error> {
        if let Some(group) = self.groups.first() {
            return Err(invalid(format!(
                "the program filling this network's access role gates files too and takes no group: name the members of group {group} as accounts instead (ownership Group answers them)"
            )));
        }
        let programs = self.programs.into_iter().map(Party::Program);
        let accounts = self.accounts.into_iter().map(Party::Account);
        Ok(accounts.chain(programs).collect())
    }
}

fn parties_schema(who: &str) -> Value {
    json!({
        "type": "object",
        "description": who,
        "properties": {
            "accounts": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "account numbers" },
            "programs": { "type": "array", "items": { "type": "string" }, "description": "programs, by id" },
            "groups": { "type": "array", "items": { "type": "integer", "minimum": 1 }, "description": "ownership's groups, by number" },
        },
    })
}

#[derive(Deserialize)]
pub(crate) struct SetListArgs {
    path: String,
    write: Option<WriteList>,
    add: Option<Parties>,
    remove: Option<Parties>,
}

pub(crate) struct SetList;

impl Tool for SetList {
    const NAME: &'static str = "files_set_list";
    const DOING: &'static str = "setting who may write";
    const ICON: &'static str = "lock";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Set who may write a path of the network's filesystem and everything beneath it that keeps no guard of its own: `write` says the whole list, in place of the one that stands; `add` and `remove` let parties in and take them off, and leave everyone else on the list as they are, so use them to change a list someone else may be changing too; none of the three clears it. Only the path's owner sets it: the account that made it, or for a folder of /home the account whose home it is (files Homes). It guards the path in files and links the guard to a policy of yours in the ownership program with those writers (one is made if you have none), and, while a program fills the network's access role, sets the same write list there, since that program gates files too.";
    const WRITES: bool = true;
    type Args = SetListArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute path" },
                "write": write_list_schema(),
                "add": parties_schema("instead of write: who may write the path from now on, beside those its list lets write already"),
                "remove": parties_schema("instead of write: who may write it no longer"),
            }),
            &["path"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: SetListArgs) -> Result<Run, Error> {
        let SetListArgs {
            path,
            write,
            add,
            remove,
        } = args;
        match (write, add, remove) {
            (write, None, None) => {
                let answer = match write {
                    Some(_) => json!({ "write": "set" }),
                    None => json!({ "write": "cleared" }),
                };
                set_list(ctx, seat.agent, path, write, answer)
            }
            (None, add, remove) => {
                let (add, remove) = (add.unwrap_or_default(), remove.unwrap_or_default());
                change_list(ctx, seat.agent, path, add, remove)
            }
            (Some(_), ..) => Err(invalid(
                "`write` says the whole list, `add` and `remove` change the one that stands: one or the other",
            )),
        }
    }
}

pub(crate) fn chunked(
    ctx: &ExecCtx,
    held_for_the_call: &[u8],
    bytes: &[u8],
) -> Result<Content, Error> {
    let chunks = bytes
        .chunks(files_contract::CHUNK_SIZE as usize)
        .enumerate()
        .map(|(index, chunk)| {
            let line = [held_for_the_call, &(index as u64).to_be_bytes()].concat();
            ctx.blob_put_on(HashKind::Sha256, files_contract::CHUNK, chunk, line)
        })
        .collect::<Result<_, _>>()?;
    Ok(Content::Chunks {
        size: bytes.len() as u64,
        chunks,
    })
}

impl Tool for Write {
    const NAME: &'static str = "files_write";
    const DOING: &'static str = "writing a file";
    const ICON: &'static str = "pencil";
    const DESCRIPTION: &'static str = "Write a text file to the network's filesystem, creating its directories, in one commit. A file already there keeps its meta, and its mode unless executable is given; files_edit changes part of a file without re-sending the rest. The whole file is replaced, so one another account changed last is written over only with base: without it the write is refused, naming who changed it, when, and the snapshot to read and give as base. Anyone writes a path that no write list covers; where the path or a folder above it carries a write list, the nearest list decides: its owner alone, its owner and the accounts, programs and groups it lists, or anyone. A program on a list allows that program's own writes; an agent's write harness carries is the agent's alone. A refusal names the list and whom it allows. /home, /shared and each /home/<name> folder itself are the network's; write inside them. Give write to set who may write the path in the same call, as files_set_list does: the file is written first, then its guard and list are set, so a refusal there fails the call with the file already written.";
    const WRITES: bool = true;
    type Args = WriteArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute file path" },
                "content": { "type": "string", "description": "the whole file" },
                "executable": { "type": "boolean", "description": "whether the file is executable; omitted, a file already there keeps its mode and a new one is not" },
                "write": write_list_schema(),
                "base": { "type": "string", "description": "the snapshot your text is based on, from a read; the write is refused if the file changed since. Omitted, it applies over the newest, unless another account changed the file last" },
                "message": message_schema(),
            }),
            &["path", "content"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: WriteArgs) -> Result<Run, Error> {
        let names_no_base = args.base.is_none();
        let base = resolved(ctx, seat.agent, snapshot(&args.base)?)?;
        let (exec, meta) = match stat(ctx, seat.agent, &args.path, None)? {
            Some(EntryInfo {
                node: Node::File { exec, .. },
                meta,
                ..
            }) => {
                if names_no_base {
                    left_by_the_agent(ctx, seat.agent, &args.path)?;
                }
                (args.executable.unwrap_or(exec), meta)
            }
            _ => (args.executable.unwrap_or(false), BTreeMap::new()),
        };
        let held_for_the_call = super::held_for(seat.thread, seat.call);
        let content = chunked(ctx, &held_for_the_call, args.content.as_bytes())?;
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
    const DOING: &'static str = "removing a file";
    const ICON: &'static str = "trash";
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
        let base = resolved(ctx, seat.agent, snapshot(&args.base)?)?;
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
    const DOING: &'static str = "moving a file";
    const ICON: &'static str = "folder-input";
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
        let base = resolved(ctx, seat.agent, snapshot(&args.base)?)?;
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

#[test]
fn a_group_is_named_alike_in_a_whole_list_and_in_a_change_of_one_and_the_access_role_takes_none() {
    let group = ownership_contract::Party::Group(4);
    let listed = json!({ "who": "listed", "accounts": [17], "groups": [4] });
    let list: WriteList = serde_json::from_value(listed).unwrap();
    let parties = vec![ownership_contract::Party::Account(17), group.clone()];
    assert_eq!(writers(&list), ownership_contract::Writers::Listed(parties));
    let refused = Ownership::try_from(list).unwrap_err();
    assert!(refused.message.contains("group 4"), "{}", refused.message);

    let let_in = json!({ "path": "/shared/plans", "add": { "groups": [4] } });
    let SetListArgs { add, .. } = serde_json::from_value(let_in).unwrap();
    let add = add.unwrap();
    assert_eq!(add.owned(), [group]);
    let refused = add.in_access().unwrap_err();
    assert!(refused.message.contains("group 4"), "{}", refused.message);
    let unread = serde_json::from_value::<Parties>(json!({ "teams": [4] }));
    assert!(
        unread.is_err(),
        "a party it cannot name is refused, never left out"
    );
}
