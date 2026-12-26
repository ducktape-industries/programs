//! Reads another program makes of files: the snapshot a name or the head names, what is at a
//! path, every byte of a file, which no block reads, and every entry beneath a prefix, each over
//! files' own queries.
use crate::{CHUNK, CHUNK_SIZE, EntryInfo, Node, PROGRAM, Query, Reply};
use ::program::{
    BlobId, Ctx, Error, QueryCtx, corrupt, invalid, not_found, stale, unexpected_reply, wrong_state,
};
use store::PageRequest;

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

pub fn resolved(ctx: &QueryCtx, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    if at.is_some() {
        return Ok(at);
    }
    match ask(ctx, Query::Head)? {
        Reply::Head(head) => Ok(head.map(|row| row.id)),
        other => Err(unexpected_reply(PROGRAM, "Head", &other)),
    }
}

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

/// The file a path names, through its symlinks, and the snapshot that says so.
pub fn file_at(
    ctx: &QueryCtx,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Option<(BlobId, BlobId)>, Error> {
    let asked = Query::Stat {
        path: path.into(),
        at: at.cloned(),
    };
    let (snapshot, entry) = match ask(ctx, asked)? {
        Reply::Stat { snapshot, entry } => (snapshot, entry),
        other => return Err(unexpected_reply(PROGRAM, "Stat", &other)),
    };
    let file = entry.and_then(|entry| match entry.node {
        Node::File { file, .. } => Some(file),
        Node::Dir { .. } | Node::Symlink { .. } => None,
    });
    Ok(snapshot.zip(file))
}

pub fn chunks(ctx: &QueryCtx, file: BlobId) -> Result<(u64, Vec<BlobId>), Error> {
    let whole = Query::Spans {
        file,
        offset: 0,
        len: u64::MAX,
    };
    match ask(ctx, whole)? {
        Reply::Spans(Some(held)) => {
            let chunks = held.spans.into_iter().map(|span| span.blob).collect();
            Ok((held.size, chunks))
        }
        Reply::Spans(None) => Err(not_found("the network holds no such file")),
        other => Err(unexpected_reply(PROGRAM, "Spans", &other)),
    }
}

/// Whether `bytes` are a file's, told by the ids of its chunks.
pub fn is_file(ctx: &QueryCtx, file: BlobId, bytes: &[u8]) -> Result<bool, Error> {
    let (size, held) = chunks(ctx, file)?;
    let pieces = bytes.chunks(CHUNK_SIZE as usize);
    let as_long = size == bytes.len() as u64 && held.len() == pieces.len();
    if !as_long {
        return Ok(false);
    }
    for (chunk, piece) in held.into_iter().zip(pieces) {
        let framed = blob::frame(CHUNK, piece).map_err(::program::kernel::error_from)?;
        if chunk != BlobId::Sha256(ctx.sha256(framed)) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn read_from(path: &str, at: Option<BlobId>, offset: usize) -> Query {
    Query::Read {
        path: path.into(),
        at,
        offset: offset as u64,
        len: u64::MAX,
    }
}

// adds what files answered of a file to `bytes`, and names the snapshot once that was its end
fn ended(path: &str, bytes: &mut Vec<u8>, answered: Reply) -> Result<(BlobId, bool), Error> {
    let Reply::Contents(contents) = answered else {
        return Err(unexpected_reply(PROGRAM, "Read", &answered));
    };
    let stalled = contents.bytes.is_empty() && !contents.eof;
    if stalled {
        return Err(corrupt(
            "file",
            path.as_bytes(),
            "files answered no bytes before the end of the file",
        ));
    }
    bytes.extend(contents.bytes);
    Ok((contents.snapshot, contents.eof))
}

/// Every byte of the file at a path and the snapshot they are of, for a query: an op asks
/// `read_all`.
pub fn read_here(
    ctx: &QueryCtx,
    path: &str,
    at: Option<BlobId>,
) -> Result<(BlobId, Vec<u8>), Error> {
    let reads_a_file_in_a_block = ctx.in_op() && file_at(ctx, path, at.as_ref())?.is_some();
    if reads_a_file_in_a_block {
        return Err(wrong_state(format!(
            "{path} is a file, and what a file holds is read outside the block"
        )));
    }
    let mut bytes = Vec::new();
    let mut at = at;
    loop {
        let answered = ask(ctx, read_from(path, at, bytes.len()))?;
        let (snapshot, whole) = ended(path, &mut bytes, answered)?;
        if whole {
            return Ok((snapshot, bytes));
        }
        at = Some(snapshot);
    }
}

/// What a path names as its bytes arrive: the snapshot, the file, and its bytes or why they did not
/// read.
pub struct Newest {
    pub snapshot: BlobId,
    pub file: BlobId,
    pub bytes: Result<Vec<u8>, Error>,
}

/// The file a path names now, read outside the block; a file that changed meanwhile is read as it is
/// by then. None where the path names no file.
pub async fn read_newest(ctx: &Ctx, path: &str) -> Result<Option<Newest>, Error> {
    let mut named = file_at(ctx, path, None)?;
    while let Some((snapshot, file)) = named {
        let bytes = read_outside(ctx, path, snapshot, file).await;
        named = file_at(ctx, path, None)?;
        let still_named = named.is_some_and(|(_, now)| now == file);
        if still_named {
            return Ok(Some(Newest {
                snapshot,
                file,
                bytes,
            }));
        }
    }
    Ok(None)
}

/// `read_here`, for an op: the file is read outside the block, at the newest snapshot (`at` none)
/// as `read_newest` reads it.
pub async fn read_all(
    ctx: &Ctx,
    path: &str,
    at: Option<BlobId>,
) -> Result<(BlobId, Vec<u8>), Error> {
    let (snapshot, bytes) = match at {
        None => match read_newest(ctx, path).await? {
            Some(newest) => (newest.snapshot, newest.bytes),
            None => return read_here(ctx, path, None),
        },
        Some(at) => match file_at(ctx, path, Some(&at))? {
            Some((snapshot, file)) => {
                let bytes = read_outside(ctx, path, snapshot, file).await;
                (
                    snapshot,
                    bytes.map_err(|error| moved(ctx, path, file, error)),
                )
            }
            None => return read_here(ctx, path, Some(at)),
        },
    };
    Ok((snapshot, bytes?))
}

// why a file of a snapshot did not read: files lets the bytes go once its path changes
fn moved(ctx: &QueryCtx, path: &str, file: BlobId, error: Error) -> Error {
    match file_at(ctx, path, None) {
        Ok(now) if now.is_none_or(|(_, now)| now != file) => stale(format!(
            "{path} changed while it was read, and files keeps only what a path holds now: read it again"
        )),
        _ => error,
    }
}

// every byte of a file at a path of a snapshot, as one validator answers them outside the block:
// refused where they are not the file's
async fn read_outside(
    ctx: &Ctx,
    path: &str,
    snapshot: BlobId,
    file: BlobId,
) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    loop {
        let query = read_from(path, Some(snapshot), bytes.len());
        let answered = ctx.query_outside(PROGRAM, &query).await?;
        let (_, whole) = ended(path, &mut bytes, answered)?;
        if whole {
            break;
        }
    }
    match is_file(ctx, file, &bytes)? {
        true => Ok(bytes),
        false => Err(corrupt(
            "file",
            file.digest(),
            format!("the bytes answered for {path} are not this file's"),
        )),
    }
}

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
