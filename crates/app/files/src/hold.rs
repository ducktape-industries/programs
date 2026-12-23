//! `HoldHead`: one folder of the head a call, the first after `after` in path order (the root and
//! the snapshot when none), held on its line with each file object and chunk in it (`lost.rs` keeps
//! a file missing one); the call that finds no folder left commits the walk's end in its own root.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, Principal, Reply, not_found, unauthorized};

use crate::objects::{
    At, CHUNK, COMMIT_CHUNKS, FILE, FileObj, SNAPSHOT, SNAPSHOT_LINE, TREE, Tree, body, decoded,
    hold_chunks, put_file, put_on, tree,
};
use crate::paths::{Roots, join, segments};
use crate::state::HEAD;
use crate::{Change, Content, Node, Op, PROGRAM};

pub(crate) fn hold_head(ctx: &ExecCtx, after: Option<String>) -> Result<(), Error> {
    if let Some(after) = &after {
        continues_its_own_chain(ctx, after)?;
    }
    let held = hold_next(ctx, after)?;
    match &held {
        Some(path) => book_the_next_call(ctx, path)?,
        None => commit_the_walks_end(ctx)?,
    }
    ctx.set_return_data(abi::encode(&held));
    Ok(())
}

fn continues_its_own_chain(ctx: &ExecCtx, after: &str) -> Result<(), Error> {
    if ctx.sent_by_program(ctx.env().program.as_str())? {
        return Ok(());
    }
    Err(unauthorized(format!(
        "HoldHead past {after} is the chain's own next call, which files books for itself: start a chain at the root with after: null, so its end follows a walk of the whole head"
    )))
}

fn book_the_next_call(ctx: &ExecCtx, path: &str) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let next = scheduler_contract::Op::Schedule {
        height: ctx.env().height.saturating_add(1),
        target: PROGRAM.into(),
        payload: abi::encode(&Op::HoldHead {
            after: Some(path.to_owned()),
        }),
    };
    ctx.emit(scheduler, &next, Reply::None);
    Ok(())
}

fn walks_end_path(ctx: &ExecCtx) -> Result<String, Error> {
    let env = ctx.env();
    let program = env.program.as_str();
    let roots = Roots::read(ctx)?;
    let Some(root) = roots.kept_by(program) else {
        return Err(not_found(format!(
            "files' params name no root {program} keeps (depth 1 or more, owner Program({program})), so the walk's end has no path the chain alone writes"
        )));
    };
    Ok(format!("/{root}/hold-head"))
}

pub(crate) fn hold_page(ctx: &ExecCtx, after: Option<String>) -> Result<Option<String>, Error> {
    match after.is_none() && walked_before(ctx)? {
        true => Ok(None),
        false => hold_next(ctx, after),
    }
}

fn walked_before(ctx: &ExecCtx) -> Result<bool, Error> {
    let Ok(end) = walks_end_path(ctx) else {
        return Ok(false);
    };
    let Some(head) = HEAD.get(ctx)? else {
        return Ok(false);
    };
    let standing = crate::tree::node_at(ctx, &head.root, &segments(&end)?, At::Head)?;
    Ok(standing.is_some())
}

fn commit_the_walks_end(ctx: &ExecCtx) -> Result<(), Error> {
    let path = walks_end_path(ctx)?;
    let text = format!(
        "HoldHead held every folder of the head, and its walk ended at height {}. The Lost query lists each file it could not hold whole.\n",
        ctx.env().height
    );
    let size = text.len() as u64;
    let chunk = put_on(ctx, CHUNK, text.into_bytes(), COMMIT_CHUNKS.to_vec())?;
    let end = vec![Change::Put {
        path,
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size,
            chunks: vec![chunk],
        },
    }];
    crate::sealed::plain(ctx, &end)?;
    let base = HEAD.get(ctx)?.map(|row| row.id);
    crate::commit::commit(
        ctx,
        Principal::Root,
        base,
        "HoldHead walked the whole head".to_owned(),
        end,
        None,
    )
}

fn hold_next(ctx: &ExecCtx, after: Option<String>) -> Result<Option<String>, Error> {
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
    let Some((folder, id)) = next else {
        return Ok(None);
    };
    let bytes = body(ctx, TREE, &id, At::Head)?;
    let dir: Tree = decoded(TREE, &id, &bytes)?;
    let lines = crate::lines::of(ctx, &folder)?;
    put_on(ctx, TREE, bytes, crate::lines::own(&lines))?;
    let mut path = folder.clone();
    for (name, node) in &dir.entries {
        let Node::File { file, .. } = node else {
            continue;
        };
        let its_lines = crate::lines::child(ctx, &lines, name)?;
        path.push(name.clone());
        hold_file(ctx, file, &path, &its_lines)?;
        path.pop();
    }
    Ok(Some(join(&folder)))
}

fn hold_file(ctx: &ExecCtx, file: &BlobId, path: &[String], lines: &[u8]) -> Result<(), Error> {
    let object_is_gone = ctx.blob_stat(*file).is_none();
    if object_is_gone {
        crate::lost::record(ctx, path, *file, vec![*file]);
        return Ok(());
    }
    let body = body(ctx, FILE, file, At::Head)?;
    let object: FileObj = decoded(FILE, file, &body)?;
    let (readable, mut missing): (Vec<BlobId>, Vec<BlobId>) = object
        .chunks
        .iter()
        .copied()
        .partition(|chunk| ctx.blob_stat(*chunk).is_some());
    if missing.is_empty() {
        crate::lost::forget(ctx, path);
        put_file(ctx, body, lines)?;
        return Ok(());
    }
    missing.sort();
    missing.dedup();
    hold_chunks(ctx, &readable, &crate::lines::chunks(lines))?;
    put_on(ctx, FILE, body, crate::lines::own(lines))?;
    crate::lost::record(ctx, path, *file, missing);
    Ok(())
}

pub(crate) fn next_folder(
    ctx: &ExecCtx,
    root: &BlobId,
    after: &[String],
) -> Result<Option<(Vec<String>, BlobId)>, Error> {
    let mut trees = vec![tree(ctx, root)?];
    for name in after {
        let below = trees.last().and_then(|dir| dir.entries.get(name)).cloned();
        let Some(Node::Dir { tree: id, .. }) = below else {
            break;
        };
        trees.push(tree(ctx, &id)?);
    }
    if trees.len() > after.len() {
        if let Some((name, id)) = first_folder(&trees[after.len()], None) {
            let mut path = after.to_vec();
            path.push(name);
            return Ok(Some((path, id)));
        }
        trees.pop();
    }
    while let Some(dir) = trees.pop() {
        let depth = trees.len();
        if let Some((name, id)) = first_folder(&dir, Some(&after[depth])) {
            let mut path = after[..depth].to_vec();
            path.push(name);
            return Ok(Some((path, id)));
        }
    }
    Ok(None)
}

fn first_folder(dir: &Tree, after: Option<&String>) -> Option<(String, BlobId)> {
    dir.entries
        .iter()
        .filter(|(name, _)| after.is_none_or(|after| *name > after))
        .find_map(|(name, node)| match node {
            Node::Dir { tree, .. } => Some((name.clone(), *tree)),
            Node::File { .. } | Node::Symlink { .. } => None,
        })
}
