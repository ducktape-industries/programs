//! The head put back on its lines, a folder a run: the first after `after` in path order (the root and
//! the snapshot when none), held on its line with each file object and chunk in it the network has.
use ::program::{BlobId, Error, ExecCtx};

use crate::Node;
use crate::folder::Folder;
use crate::objects::{
    At, FILE, FileObj, SNAPSHOT, SNAPSHOT_LINE, TREE, body, decoded, folder, hold_chunks, put_on,
};
use crate::paths::{join, segments};
use crate::state::HEAD;

pub(crate) fn hold_next(ctx: &ExecCtx, after: Option<String>) -> Result<Option<String>, Error> {
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(None);
    };
    let next = match after {
        None => {
            let snapshot = body(ctx, SNAPSHOT, &head.id, At::Head)?;
            put_on(ctx, SNAPSHOT, snapshot, SNAPSHOT_LINE.to_vec())?;
            Some((Vec::new(), head.root))
        }
        Some(after) => next_folder(ctx, &head.root, &segments(&after)?)?,
    };
    let Some((at, id)) = next else {
        return Ok(None);
    };
    let held = folder(ctx, &id, At::Head)?;
    let lines = crate::lines::of(ctx, &at)?;
    put_on(ctx, TREE, held.bytes().to_vec(), crate::lines::own(&lines))?;
    for entry in held.nodes() {
        let (name, Node::File { file, .. }) = entry? else {
            continue;
        };
        let its_lines = crate::lines::child(ctx, &lines, name)?;
        hold_file(ctx, &file, &its_lines)?;
    }
    Ok(Some(join(&at)))
}

fn hold_file(ctx: &ExecCtx, file: &BlobId, lines: &[u8]) -> Result<(), Error> {
    let held = |id: &BlobId| ctx.blob_stat(*id).is_some();
    if !held(file) {
        return Ok(());
    }
    let body = body(ctx, FILE, file, At::Head)?;
    let object: FileObj = decoded(FILE, file, &body)?;
    let readable: Vec<BlobId> = object.chunks.into_iter().filter(held).collect();
    hold_chunks(ctx, &readable, &crate::lines::chunks(lines))?;
    put_on(ctx, FILE, body, crate::lines::own(lines))?;
    Ok(())
}

pub(crate) fn next_folder(
    ctx: &ExecCtx,
    root: &BlobId,
    after: &[String],
) -> Result<Option<(Vec<String>, BlobId)>, Error> {
    let mut trees = vec![folder(ctx, root, At::Head)?];
    for name in after {
        let below = trees.last().map(|dir| dir.node(name)).transpose()?;
        let Some(Node::Dir { tree, .. }) = below.flatten() else {
            break;
        };
        trees.push(folder(ctx, &tree, At::Head)?);
    }
    if trees.len() > after.len() {
        if let Some((name, id)) = first_folder(&trees[after.len()], "")? {
            let mut path = after.to_vec();
            path.push(name);
            return Ok(Some((path, id)));
        }
        trees.pop();
    }
    while let Some(dir) = trees.pop() {
        let depth = trees.len();
        if let Some((name, id)) = first_folder(&dir, &after[depth])? {
            let mut path = after[..depth].to_vec();
            path.push(name);
            return Ok(Some((path, id)));
        }
    }
    Ok(None)
}

fn first_folder(dir: &Folder, after: &str) -> Result<Option<(String, BlobId)>, Error> {
    for entry in dir.nodes_after(after) {
        if let (name, Node::Dir { tree, .. }) = entry? {
            return Ok(Some((name.to_owned(), tree)));
        }
    }
    Ok(None)
}
