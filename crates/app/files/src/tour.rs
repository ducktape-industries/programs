//! The tour of the head's entries in path order, each past the one before it, a run at a time: the one
//! that gives entries older than their rows and words both enters no sealed folder, whose names are ids,
//! and a folder moved from ahead of it to behind takes it back to that folder.
use ::program::{AccountNumber, BlobId, Error, ExecCtx};

use crate::Node;
use crate::extensions::Index;
use crate::folder::Folder;
use crate::objects::{At, Folders};
use crate::paths::join;
use crate::state::HEAD;
use crate::tree::TreeEdit;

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
    let tree = TreeEdit::over(&folders, Some(head.root));
    let index = Index::beside(ctx, &tree);
    let is_sealed = |path: &[String]| Ok(crate::sealed::at(ctx, &join(path))?.is_some());
    let mut rows = 0;
    while rows < rows_at_most {
        let Some(entry) = entry_past(&folders, &head.root, &past, is_sealed)? else {
            return Ok(None);
        };
        let Entry { path: at, node, .. } = entry;
        rows += 1 + index.put_older(&at, node)?;
        past = at;
    }
    Ok(Some(past))
}

pub(crate) fn taken_back(past: &[String], from: &[String], to: &[String]) -> Option<Vec<String>> {
    let is_behind = to <= past;
    let was_toured = (from < past) & !past.starts_with(from);
    (is_behind & !was_toured).then(|| to.to_vec())
}

pub(crate) struct Entry {
    pub(crate) path: Vec<String>,
    pub(crate) node: Node,
    pub(crate) creator: Option<AccountNumber>,
}

/// The head's entry next past a path, in path order.
pub(crate) fn entry_past(
    folders: &Folders,
    root: &BlobId,
    past: &[String],
    is_passed_by: impl Fn(&[String]) -> Result<bool, Error>,
) -> Result<Option<Entry>, Error> {
    let mut open: Vec<Folder> = vec![folders.at(root, At::Head)?];
    for name in past {
        let below = open.last().map(|dir| dir.node(name)).transpose()?;
        let Some(Node::Dir { tree, .. }) = below.flatten() else {
            break;
        };
        open.push(folders.at(&tree, At::Head)?);
    }
    let is_a_folder = open.len() > past.len();
    let stays_closed = is_a_folder && is_passed_by(past)?;
    if stays_closed {
        open.pop();
    }
    while let Some(dir) = open.pop() {
        let depth = open.len();
        let after = past.get(depth).map_or("", String::as_str);
        if let Some(entry) = dir.nodes_after(after).next() {
            let (name, node) = entry?;
            let mut path = past[..depth].to_vec();
            path.push(name.to_owned());
            let creator = dir.creator(name)?;
            return Ok(Some(Entry {
                path,
                node,
                creator,
            }));
        }
    }
    Ok(None)
}
