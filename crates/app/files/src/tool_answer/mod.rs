//! The files_* tools, answered by files itself as the JSON each shows: what they read here and in
//! `diff.rs`, what they write in `writes.rs`, and who may write a path in `lists.rs`.
mod diff;
mod lists;
mod writes;

pub(crate) use writes::{leaves, needs, run};

use ::program::{BlobId, Error, QueryCtx, invalid};
use files_contract::client::snapshot;
use files_contract::tool::{
    FindArgs, GrepArgs, HistoryArgs, ListArgs, ReadArgs, ToolOp, ToolQuery,
};
use serde_json::{Value, json};
use text_reads::sought::{Mode, matched, sought};
use text_reads::{WHOLE_UP_TO, lines};
use tool_answers::{Names, blob, limited, listed_page, next, utc};

use crate::{EntryInfo, Node, PageResponse, Reply, SnapshotRow, queries};

pub const FILES: [(&str, &str); 11] = [
    ("files_list", include_str!("../../tools/files_list.toml")),
    ("files_read", include_str!("../../tools/files_read.toml")),
    ("files_find", include_str!("../../tools/files_find.toml")),
    ("files_grep", include_str!("../../tools/files_grep.toml")),
    (
        "files_history",
        include_str!("../../tools/files_history.toml"),
    ),
    ("files_write", include_str!("../../tools/files_write.toml")),
    ("files_edit", include_str!("../../tools/files_edit.toml")),
    (
        "files_set_list",
        include_str!("../../tools/files_set_list.toml"),
    ),
    (
        "files_remove",
        include_str!("../../tools/files_remove.toml"),
    ),
    ("files_move", include_str!("../../tools/files_move.toml")),
    ("files_diff", include_str!("../../tools/files_diff.toml")),
];

pub(crate) fn described(tool: &ToolOp) -> (String, Vec<describe::Field>) {
    match tool {
        ToolOp::Write(args) => {
            let fields = lists::fields_of(args.write.as_ref(), None, None);
            (format!("Write {}", args.path), fields)
        }
        ToolOp::Edit(args) => (format!("Edit {}", args.path), Vec::new()),
        ToolOp::SetList(args) => {
            let (write, add, remove) = (&args.write, &args.add, &args.remove);
            let fields = lists::fields_of(write.as_ref(), add.as_ref(), remove.as_ref());
            let title = match fields.is_empty() {
                true => format!("Take the write list of {} away", args.path),
                false => format!("Set who may write {}", args.path),
            };
            (title, fields)
        }
        ToolOp::Remove(args) => (format!("Remove {}", args.path), Vec::new()),
        ToolOp::Move(args) => (format!("Move {} to {}", args.from, args.to), Vec::new()),
    }
}

pub(crate) fn answer(ctx: &QueryCtx, tool: ToolQuery) -> Result<Reply, Error> {
    let mut found_nothing = false;
    let answer = match tool {
        ToolQuery::List(args) => list(ctx, args)?,
        ToolQuery::Read(args) => read(ctx, args)?,
        ToolQuery::Find(args) => find(ctx, args)?,
        ToolQuery::Grep(args) => {
            let begins = args.cursor.is_none();
            let (answer, found) = grep(ctx, args)?;
            found_nothing = begins && !found;
            answer
        }
        ToolQuery::History(args) => history(ctx, args)?,
        ToolQuery::Diff(args) => diff::read(ctx, args)?,
    };
    Ok(Reply::Tool {
        json: answer.to_string(),
        found_nothing,
    })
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

fn listing(snapshot: Option<BlobId>, entries: &PageResponse<EntryInfo>) -> Value {
    json!({
        "snapshot": snapshot.as_ref().map(blob),
        "entries": entries.items.iter().map(entry).collect::<Vec<_>>(),
        "next": next(&entries.next),
    })
}

fn list(ctx: &QueryCtx, args: ListArgs) -> Result<Value, Error> {
    let at = snapshot(&args.snapshot)?;
    let page = limited(&args.cursor, args.limit)?;
    let (snapshot, entries) = queries::list(ctx, &args.path, at.as_ref(), &page)?;
    Ok(listing(snapshot, &entries))
}

fn by_lines(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
    pick: impl FnOnce(&str) -> Result<lines::Picked, Error>,
) -> Result<Value, Error> {
    let read = queries::read(ctx, path, at, 0, u64::MAX)?;
    let text = String::from_utf8(read.bytes).map_err(|_| {
        invalid(format!(
            "{path} is not UTF-8 text: open an image or a PDF with image_view, read another file by offset and length"
        ))
    })?;
    let picked = pick(&text)?;
    let value = json!({
        "snapshot": blob(&read.snapshot),
        "size": text.len(),
        "eof": picked.last >= picked.total,
    });
    lines::reply(&text, picked, value)
}

fn read(ctx: &QueryCtx, args: ReadArgs) -> Result<Value, Error> {
    let at = snapshot(&args.snapshot)?;
    let path = args.path.as_str();
    let ranged = args.offset.is_some() || args.length.is_some();
    let whole = args.whole.unwrap_or(false);
    let whole_with_a_slice = whole && (ranged || args.lines.is_some() || args.heading.is_some());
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
            return by_lines(ctx, path, at.as_ref(), |text| lines::range(text, from, to));
        }
        (None, Some(heading)) => {
            return by_lines(ctx, path, at.as_ref(), |text| {
                lines::section(text, &heading)
            });
        }
    }
    let offset = args.offset.unwrap_or(0);
    let len = args.length.unwrap_or(u64::MAX);
    let contents = queries::read(ctx, path, at.as_ref(), offset, len)?;
    let outlined = !ranged && !whole && contents.size > WHOLE_UP_TO;
    if outlined && let Ok(text) = std::str::from_utf8(&contents.bytes) {
        let slices = "by lines, by heading, or by offset and length";
        let mut value = lines::outline(text, lines::Outline::of(Some(path)), slices);
        value["snapshot"] = blob(&contents.snapshot);
        value["size"] = json!(contents.size);
        return Ok(value);
    }
    let mut value = json!({
        "snapshot": blob(&contents.snapshot),
        "size": contents.size,
        "offset": contents.offset,
        "eof": contents.eof,
    });
    match String::from_utf8(contents.bytes) {
        Ok(text) => value["text"] = json!(text),
        Err(binary) => {
            let bytes = binary.into_bytes();
            value["binary_bytes"] = json!(bytes.len());
            let image_view_shows_it =
                model_wire::picture::format(&bytes).is_some() || bytes.starts_with(b"%PDF-");
            if image_view_shows_it {
                value["open_with"] = json!("image_view");
            }
        }
    }
    Ok(value)
}

fn find(ctx: &QueryCtx, args: FindArgs) -> Result<Value, Error> {
    let page = limited(&args.cursor, args.limit)?;
    let (snapshot, mut entries) = match (&args.extension, &args.prefix) {
        (Some(_), _) if args.snapshot.is_some() => {
            return Err(invalid(
                "extension finds files as they stand now: leave snapshot out",
            ));
        }
        (Some(extension), _) => {
            let entries = crate::extensions::find(ctx, extension.trim_start_matches('.'), &page)?;
            (crate::state::HEAD.get(ctx)?.map(|head| head.id), entries)
        }
        (None, Some(prefix)) => {
            let at = snapshot(&args.snapshot)?;
            queries::find(ctx, prefix, at.as_ref(), &page)?
        }
        (None, None) => {
            return Err(invalid(
                "give prefix, a path's start like /shared/, or extension, like csv",
            ));
        }
    };
    let prefix = args.prefix.as_deref().unwrap_or_default();
    entries.items.retain(|entry| entry.path.starts_with(prefix));
    let mut found = listing(snapshot, &entries);
    if args.extension.is_some() {
        found["order"] = json!("newest created first");
    }
    Ok(found)
}

// the page, and whether anything is on it
fn grep(ctx: &QueryCtx, args: GrepArgs) -> Result<(Value, bool), Error> {
    let sought = sought("files_grep", args.pattern, args.patterns, args.ignore_case)?;
    let prefix = args.prefix.unwrap_or_else(|| "/".into());
    let at = snapshot(&args.snapshot)?;
    let page = limited(&args.cursor, args.limit)?;
    let (patterns, fold) = (&sought.patterns, sought.fold);
    let mode = args.mode.unwrap_or_default();
    let (snapshot, key, answers, more) = match mode {
        Mode::Lines => {
            let (snapshot, hits) =
                queries::grep_any(ctx, patterns, fold, &prefix, at.as_ref(), &page)?;
            let lines: Vec<Value> = hits
                .items
                .iter()
                .map(|hit| sought.shown(&hit.path, Some(hit.line), &hit.text, &hit.patterns))
                .collect();
            (snapshot, "hits", lines, hits.next)
        }
        Mode::Files | Mode::Count => {
            let count = mode == Mode::Count;
            let (snapshot, files) =
                queries::grep_files(ctx, patterns, fold, &prefix, at.as_ref(), count, &page)?;
            let paths = files
                .items
                .into_iter()
                .map(|file| matched(file.path, file.hits))
                .collect();
            (snapshot, "files", paths, files.next)
        }
    };
    let found = !answers.is_empty();
    let mut answer = listed_page(key, answers, &more);
    answer["snapshot"] = json!(snapshot.as_ref().map(blob));
    Ok((answer, found))
}

// `last_change` also answers the oldest commit it can vouch for, which may not have touched the path
fn recorded_change(ctx: &QueryCtx, path: &str) -> Result<Option<SnapshotRow>, Error> {
    let Some(last) = queries::last_change(ctx, path)? else {
        return Ok(None);
    };
    match last.parent {
        Some(before) => queries::changed_since(ctx, path, &before),
        None => {
            let (_, made_by_it) = queries::stat(ctx, path, None)?;
            Ok(made_by_it.map(|_| last))
        }
    }
}

const REFUSED: &str = "a change that was refused left nothing here: network_activity of whoever says they made one lists the ops they sent and whether each applied";

fn history(ctx: &QueryCtx, args: HistoryArgs) -> Result<Value, Error> {
    let commit = |names: &Names, row: &SnapshotRow| {
        json!({
            "snapshot": blob(&row.id),
            "seq": row.seq,
            "author": names.said(&row.author),
            "height": row.height,
            "time": utc(row.time),
            "message": row.message,
        })
    };
    if let Some(path) = args.path {
        let last = recorded_change(ctx, &path)?;
        let last = last.map(|row| commit(&Names::of(ctx, [&row.author]), &row));
        return Ok(json!({ "last_change": last, "note": REFUSED }));
    }
    let rows = queries::history(ctx, &limited(&args.cursor, args.limit)?)?;
    let names = Names::of(ctx, rows.items.iter().map(|row| &row.author));
    let snapshots: Vec<Value> = rows.items.iter().map(|row| commit(&names, row)).collect();
    Ok(json!({ "snapshots": snapshots, "next": next(&rows.next) }))
}
