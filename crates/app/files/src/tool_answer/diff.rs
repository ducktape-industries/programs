//! files_diff: one file's text at two snapshots, as a patch, with what each side is.
use ::program::{BlobId, Error, QueryCtx, invalid, not_found};
use files_contract::client::{PATCH_COST, PATCH_SIDE_BYTES, named_snapshot};
use files_contract::tool::DiffArgs;
use serde_json::{Value, json};
use text_reads::{WHOLE_UP_TO, lines};
use tool_answers::blob;

use super::entry;
use crate::{EntryInfo, Node, queries};

fn size_of(entry: Option<&EntryInfo>) -> u64 {
    match entry.map(|entry| &entry.node) {
        Some(Node::File { size, .. }) => *size,
        Some(Node::Symlink { target }) => target.len() as u64,
        Some(Node::Dir { .. }) | None => 0,
    }
}

fn contents(
    ctx: &QueryCtx,
    path: &str,
    at: &BlobId,
    entry: Option<&EntryInfo>,
) -> Result<Vec<u8>, Error> {
    let Some(entry) = entry else {
        return Ok(Vec::new());
    };
    match &entry.node {
        Node::Dir { .. } => Err(invalid(format!("{path} is a directory, not a file"))),
        Node::Symlink { target } => Ok(target.clone().into_bytes()),
        Node::File { .. } => Ok(queries::read(ctx, path, Some(at), 0, u64::MAX)?.bytes),
    }
}

fn patch(text: &str, pick: Option<(u64, u64)>, whole: bool) -> Result<Value, Error> {
    let mut value = json!({
        "size": text.len(),
        "total_lines": text.split_inclusive('\n').count(),
    });
    if let Some((from, to)) = pick {
        let picked = lines::range(text, from, to)?;
        value["lines"] = json!([picked.first, picked.last]);
        value["eof"] = json!(picked.last >= picked.total);
        value["text"] = json!(picked.text);
        return Ok(value);
    }
    let long = !whole && text.len() as u64 > WHOLE_UP_TO;
    if long {
        value["left_out"] = json!(format!(
            "the diff is over {WHOLE_UP_TO} bytes: read it by lines, or ask whole: true for all of it"
        ));
        return Ok(value);
    }
    value["text"] = json!(text);
    value["eof"] = json!(true);
    Ok(value)
}

pub(super) fn read(ctx: &QueryCtx, args: DiffArgs) -> Result<Value, Error> {
    let whole = args.whole.unwrap_or(false);
    let conflicting_slices = whole && args.lines.is_some();
    if conflicting_slices {
        return Err(invalid(
            "whole reads the patch whole: give it without lines",
        ));
    }
    let path = args.path.as_str();
    let from = named_snapshot(&args.from)?;
    let to = named_snapshot(&args.to)?;
    let (_, before) = queries::stat(ctx, path, Some(&from))?;
    let (_, after) = queries::stat(ctx, path, Some(&to))?;
    let absent = before.is_none() && after.is_none();
    if absent {
        return Err(not_found(format!("{path} is absent from both snapshots")));
    }
    let mut value = json!({
        "path": path,
        "from": blob(&from),
        "to": blob(&to),
        "before": before.as_ref().map(entry),
        "after": after.as_ref().map(entry),
        "changed": before != after,
    });
    let largest_side = size_of(before.as_ref()).max(size_of(after.as_ref()));
    if largest_side > PATCH_SIDE_BYTES {
        value["oversize"] = json!("too large");
        return Ok(value);
    }
    let old = contents(ctx, path, &from, before.as_ref())?;
    let new = contents(ctx, path, &to, after.as_ref())?;
    let is_binary = |side: &[u8]| side.contains(&0) || std::str::from_utf8(side).is_err();
    let binary = is_binary(&old) || is_binary(&new);
    value["binary"] = json!(binary);
    if binary {
        return Ok(value);
    }
    let max_cost = usize::try_from(PATCH_COST).unwrap_or(usize::MAX);
    let bytes = match gitcore::diff::unified(&old, &new, 0, max_cost) {
        Err(gitcore::Error::CapReached) => {
            value["oversize"] = json!("too different");
            return Ok(value);
        }
        unified => unified.map_err(|error| invalid(format!("cannot diff {path}: {error}")))?,
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| invalid(format!("the text patch is not UTF-8: {error}")))?;
    value["patch"] = patch(&text, args.lines, whole)?;
    Ok(value)
}
