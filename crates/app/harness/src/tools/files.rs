//! The network's files as harness's own tools use them, by the `files` trait: what stands at a path
//! and what it holds, as the agent may read it, and a file written of blobs the network has already.
use std::collections::BTreeMap;

use ::program::within::{Sealed, filler};
use ::program::{BlobId, Error, ExecCtx, QueryCtx, not_found, wrong_state};
use files_trait::{BLOB_KIND, Change, Commit, EntryInfo, Node, Op, Snapshot};
use identity_contract::AccountNumber;
use serde_json::{Value, json};

use super::{Run, Write};

/// A file's bytes by the blobs that hold them, each on the network already.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Content {
    pub size: u64,
    pub blobs: Vec<BlobId>,
}

fn read<T>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    read: impl FnOnce(&QueryCtx) -> Result<T, Error>,
) -> Result<T, Error> {
    let files = filler::<Op>(ctx)?;
    crate::readers::read(ctx, agent, &files, read)
}

pub(super) fn snapshot_schema() -> Value {
    json!({ "type": "string", "description": "a snapshot id (64 hex digits) to read at; omitted, the newest" })
}

pub(super) fn snapshot(named: &Option<String>) -> Result<Option<BlobId>, Error> {
    let named = named.as_deref().map(str::parse::<Snapshot>).transpose()?;
    Ok(named.map(Snapshot::id))
}

pub(crate) fn resolved(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: Option<BlobId>,
) -> Result<Option<BlobId>, Error> {
    read(ctx, agent, |ctx| {
        let at = files_trait::resolved(ctx, at.map(Snapshot::named))?;
        Ok(at.map(Snapshot::id))
    })
}

pub(crate) fn stat(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Option<EntryInfo>, Error> {
    read(ctx, agent, |ctx| {
        files_trait::stat(ctx, path, at.copied().map(Snapshot::named))
    })
}

pub(crate) fn content(
    ctx: &QueryCtx,
    agent: AccountNumber,
    file: BlobId,
) -> Result<Content, Error> {
    read(ctx, agent, |ctx| {
        let held = files_trait::held(ctx, file)?;
        let held = held.ok_or_else(|| not_found("the network holds no such file"))?;
        Ok(Content {
            size: held.size,
            blobs: held.blobs(),
        })
    })
}

pub(crate) fn begins(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
    len: u64,
) -> Result<Vec<u8>, Error> {
    read(ctx, agent, |ctx| {
        files_trait::begins(ctx, path, at.copied().map(Snapshot::named), len)
    })
}

// a file's bytes, for a tool that answers outside the block; one that runs in a block asks
// `with_file`
pub(crate) fn read_here(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Vec<u8>, Error> {
    read(ctx, agent, |ctx| {
        let (_, bytes) = files_trait::read_here(ctx, path, at.copied().map(Snapshot::named))?;
        Ok(bytes)
    })
}

// the run a file's bytes lead to, for a tool that works on them: they cross a block, so one that only
// passes a file on names its `content`
pub(super) fn with_file(
    ctx: &ExecCtx,
    agent: AccountNumber,
    path: String,
    at: Option<BlobId>,
    then: impl FnOnce(&ExecCtx, Vec<u8>) -> Result<Run, Error> + 'static,
) -> Result<Run, Error> {
    let then = |ctx: &ExecCtx, files: Vec<(BlobId, Vec<u8>)>| {
        let (_, bytes) = files
            .into_iter()
            .next()
            .ok_or_else(|| wrong_state("a run that asks for one file goes on with it"))?;
        then(ctx, bytes)
    };
    read(ctx, agent, |_| {
        Ok(Run::Files {
            files: vec![(path, at)],
            then: Box::new(then),
        })
    })
}

/// Puts bytes on the network, held on lines beneath `line` until the call that puts them ends.
pub(super) fn put_on(ctx: &ExecCtx, line: &[u8], bytes: &[u8]) -> Result<Content, Error> {
    let blobs = files_trait::put_blobs(ctx, line, bytes)?;
    let size = bytes.len() as u64;
    Ok(Content { size, blobs })
}

/// Holds blobs another put on lines beneath `line`, as `put_on` holds those it puts. No block of
/// harness reads one, so a network with storages may keep them there.
pub(crate) fn hold_blobs(ctx: &ExecCtx, line: &[u8], blobs: &[BlobId]) -> Result<(), Error> {
    ctx.blob_unread(BLOB_KIND);
    for (index, blob) in (0u64..).zip(blobs) {
        ctx.blob_hold_on(*blob, [line, &index.to_be_bytes()].concat())?;
    }
    Ok(())
}

/// The write that puts a file at a path as the agent, over the file that stands there now; files
/// refuses it where a folder does. Its output is the snapshot it makes (`files_trait::committed`).
pub(super) fn put(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: String,
    content: Content,
    message: String,
) -> Result<Write, Error> {
    let newest = resolved(ctx, agent, None)?;
    let stands = stat(ctx, agent, &path, newest.as_ref())?;
    let over_a_file = stands.is_some_and(|entry| !matches!(entry.node, Node::Dir { .. }));
    let Content { size, blobs } = content;
    let commit = Commit {
        base: newest.filter(|_| over_a_file).map(Snapshot::named),
        message,
        changes: vec![Change::Put {
            path,
            exec: false,
            meta: BTreeMap::new(),
            size,
            blobs,
        }],
    };
    Ok(Write {
        target: filler::<Op>(ctx)?,
        payload: Sealed::of::<Op>(&Op::Commit(commit)).bytes(),
        rollback: false,
    })
}

/// What the file at a path holds; none where no file stands there.
pub(super) fn content_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: &BlobId,
) -> Result<Option<Content>, Error> {
    match stat(ctx, agent, path, Some(at))?.map(|entry| entry.node) {
        Some(Node::File { file, .. }) => content(ctx, agent, file).map(Some),
        Some(Node::Dir { .. } | Node::Symlink { .. }) | None => Ok(None),
    }
}
