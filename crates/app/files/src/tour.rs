//! The tour that gives the entries older than their rows and words both: the head's entries in path
//! order, each past the one before it, a run at a time. It enters no sealed folder, whose names are ids,
//! and a folder moved from ahead of it to behind takes it back to that folder.
use ::program::{BlobId, Error, ExecCtx, QueryCtx};

use crate::Node;
use crate::folder::Folder;
use crate::objects::{At, Folders};
use crate::paths::join;
use crate::state::HEAD;

pub(crate) const ROWS_A_RUN: u64 = 100;

pub(crate) fn index_past(
    ctx: &ExecCtx,
    mut past: Vec<String>,
    rows_at_most: u64,
) -> Result<Option<Vec<String>>, Error> {
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(None);
    };
    let folders = Folders::of(ctx);
    let mut rows = 0;
    while rows < rows_at_most {
        let Some((at, node)) = entry_past(ctx, &folders, &head.root, &past)? else {
            return Ok(None);
        };
        rows += 1 + crate::extensions::put_older(ctx, join(&at), node)?;
        past = at;
    }
    Ok(Some(past))
}

pub(crate) fn taken_back(past: &[String], from: &[String], to: &[String]) -> Option<Vec<String>> {
    let is_behind = to <= past;
    let was_toured = (from < past) & !past.starts_with(from);
    (is_behind & !was_toured).then(|| to.to_vec())
}

fn entry_past(
    ctx: &QueryCtx,
    folders: &Folders,
    root: &BlobId,
    past: &[String],
) -> Result<Option<(Vec<String>, Node)>, Error> {
    let mut open: Vec<Folder> = vec![folders.at(root, At::Head)?];
    for name in past {
        let below = open.last().map(|dir| dir.node(name)).transpose()?;
        let Some(Node::Dir { tree, .. }) = below.flatten() else {
            break;
        };
        open.push(folders.at(&tree, At::Head)?);
    }
    let is_a_folder = open.len() > past.len();
    if is_a_folder & crate::sealed::at(ctx, &join(past))?.is_some() {
        open.pop();
    }
    while let Some(dir) = open.pop() {
        let depth = open.len();
        let after = past.get(depth).map_or("", String::as_str);
        if let Some(entry) = dir.nodes_after(after).next() {
            let (name, node) = entry?;
            let mut at = past[..depth].to_vec();
            at.push(name.to_owned());
            return Ok(Some((at, node)));
        }
    }
    Ok(None)
}
