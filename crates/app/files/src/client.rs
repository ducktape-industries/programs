//! Reads another program makes of files: the snapshot a name or the head names, what is at a
//! path, every byte of a file and every entry beneath a prefix, each over files' own queries;
//! and what a placed program reads at a path, from files' rows and the tree blobs they name.
use ::program::{BlobId, Error, QueryCtx, invalid, not_found, unexpected_reply};
use store::PageRequest;

use crate::objects::{At, digest};
use crate::paths::segments;
use crate::state::{HEAD, HISTORY, SNAPSHOTS, newest_first};
use crate::tree::{Followed, follow};
use crate::{EntryInfo, Node, PROGRAM, Query, Reply};

pub const PATCH_SIDE_BYTES: u64 = 262_144;

pub const PATCH_COST: u64 = 1024;

fn ask(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    ctx.query(PROGRAM, &query)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    digits
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

pub fn named_snapshot(text: &str) -> Result<BlobId, Error> {
    let digest: [u8; 32] = unhex(text)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| invalid("a snapshot is 64 hex digits"))?;
    Ok(BlobId::Sha256(digest))
}

pub fn snapshot(text: &Option<String>) -> Result<Option<BlobId>, Error> {
    text.as_deref().map(named_snapshot).transpose()
}

// The snapshot `at` names, or files' newest while none is named; `None` while files holds
// nothing yet.
pub fn resolved(ctx: &QueryCtx, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    if at.is_some() {
        return Ok(at);
    }
    match ask(ctx, Query::Head)? {
        Reply::Head(head) => Ok(head.map(|row| row.id)),
        other => Err(unexpected_reply(PROGRAM, "Head", &other)),
    }
}

// What is at `path` in the snapshot `at`, or `None` while nothing is.
pub fn stat(ctx: &QueryCtx, path: &str, at: Option<&BlobId>) -> Result<Option<EntryInfo>, Error> {
    let asked = Query::Stat {
        path: path.into(),
        at: at.cloned(),
    };
    match ask(ctx, asked)? {
        Reply::Stat { entry, .. } => Ok(entry),
        other => Err(unexpected_reply(PROGRAM, "Stat", &other)),
    }
}

pub fn placed_node(ctx: &QueryCtx, path: &str, at: Option<&BlobId>) -> Result<Option<Node>, Error> {
    let segments = segments(path)?;
    let (row, age) = match at {
        None => (HEAD.row_of(ctx, PROGRAM)?, At::Head),
        Some(id) => {
            let unknown = || {
                not_found(format!(
                    "files minted no snapshot {}",
                    abi::hex(id.digest())
                ))
            };
            let seq = SNAPSHOTS
                .row_of(ctx, PROGRAM, &digest(id)?)?
                .ok_or_else(unknown)?;
            let row = HISTORY
                .row_of(ctx, PROGRAM, &newest_first(seq))?
                .ok_or_else(unknown)?;
            (Some(row), At::Older)
        }
    };
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(match follow(ctx, &row.root, &segments, age)? {
        Followed::Reached { node, .. } => Some(node),
        Followed::Dangling { target, .. } => Some(Node::Symlink { target }),
        Followed::Missing => None,
    })
}

// Every byte of the file at `path` in the snapshot `at`: files answers a read as far as it
// serves at once, and the next read goes on from there to the file's end.
pub fn read_all(ctx: &QueryCtx, path: &str, at: Option<&BlobId>) -> Result<Vec<u8>, Error> {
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
pub fn beneath(ctx: &QueryCtx, prefix: &str, at: Option<&BlobId>) -> Result<Vec<EntryInfo>, Error> {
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
            other => return Err(unexpected_reply(PROGRAM, "Find", &other)),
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
