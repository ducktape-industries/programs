//! Reads another program makes of files: the snapshot a name or the head names, what is at a
//! path, every byte of a file and every entry beneath a prefix, each over files' own queries.
use crate::{EntryInfo, PROGRAM, Query, Reply};
use ::program::{BlobId, Error, QueryCtx, invalid, unexpected_reply};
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
