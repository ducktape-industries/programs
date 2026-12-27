//! What a snapshot is made of, each a kernel blob: chunks of bytes, files that list their chunks,
//! trees of named nodes with each one's creator and write list, in pages where wide (`page.rs`), and
//! snapshots naming a root tree. Each tree and file is held on its path's lines (`lines.rs`).

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{
    AccountNumber, Blob, BlobId, Error, ExecCtx, HashKind, Ownership, Principal, QueryCtx, corrupt,
    invalid, not_found,
};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::folder::{Folder, Read};
pub(crate) use crate::{CHUNK, FILE, FileObj};
use crate::{CHUNK_SIZE, Node, Span, Spans, chunk_len};

pub(crate) const SNAPSHOT: &str = "snapshot";

pub(crate) fn spans_of(object: &FileObj, offset: u64, len: u64) -> Result<Vec<Span>, u64> {
    let pieces = object.pieces(offset, len)?;
    let spans = pieces.into_iter().map(|piece| Span {
        blob: piece.chunk,
        from: piece.within,
        len: piece.take,
    });
    Ok(spans.collect())
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Tree {
    pub(crate) entries: BTreeMap<String, Node>,
    pub(crate) access: BTreeMap<String, Access>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Access {
    pub(crate) creator: Option<AccountNumber>,
    pub(crate) write: Option<Ownership>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct SnapshotObj {
    pub(crate) root: BlobId,
    pub(crate) parent: Option<BlobId>,
    pub(crate) author: Principal,
    pub(crate) height: u64,
    pub(crate) time: u64,
    pub(crate) message: String,
}

pub(crate) const COMMIT_CHUNKS: &[u8] = b"c";

pub(crate) const SNAPSHOT_LINE: &[u8] = b"s";

pub(crate) fn hold_chunks(ctx: &ExecCtx, chunks: &[BlobId], prefix: &[u8]) -> Result<(), Error> {
    if !chunks.is_empty() {
        ctx.blob_unread(CHUNK);
    }
    for id in chunks {
        let mut line = prefix.to_vec();
        line.extend_from_slice(&abi::encode(id));
        ctx.blob_hold_on(*id, line)?;
    }
    Ok(())
}

pub(crate) fn put_file(ctx: &ExecCtx, body: Vec<u8>, lines: &[u8]) -> Result<BlobId, Error> {
    let file: FileObj =
        abi::decode(&body).map_err(|refusal| corrupt(FILE, &[], refusal.sentence))?;
    hold_chunks(ctx, &file.chunks, &crate::lines::chunks(lines))?;
    put_on(ctx, FILE, body, crate::lines::own(lines))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    Head,
    Older,
}

pub(crate) fn digest(id: &BlobId) -> Result<[u8; 32], Error> {
    match id {
        BlobId::Sha256(digest) => Ok(*digest),
        BlobId::Sha1(_) => Err(invalid("files names its objects by sha256")),
    }
}

pub(crate) fn put_on(
    ctx: &ExecCtx,
    kind: &str,
    body: Vec<u8>,
    line: Vec<u8>,
) -> Result<BlobId, Error> {
    ctx.blob_put_on(HashKind::Sha256, kind, body, line)
}

pub(crate) fn put_snapshot(ctx: &ExecCtx, snapshot: &SnapshotObj) -> Result<BlobId, Error> {
    put_on(ctx, SNAPSHOT, abi::encode(snapshot), SNAPSHOT_LINE.to_vec())
}

pub(crate) fn pruned(kind: &str, id: &BlobId) -> Error {
    not_found(format!(
        "{kind} {} is pruned on this node: files keeps the newest contents of each path alone, and only an archival node, where the network has one, keeps older ones",
        abi::hex(id.digest())
    ))
}

pub(crate) fn blob(ctx: &QueryCtx, kind: &str, id: &BlobId, at: At) -> Result<Blob, Error> {
    ctx.blob_get(*id).ok_or_else(|| match at {
        At::Head => corrupt(kind, id.digest(), "the network holds no such blob"),
        At::Older => pruned(kind, id),
    })
}

pub(crate) fn body(ctx: &QueryCtx, kind: &str, id: &BlobId, at: At) -> Result<Vec<u8>, Error> {
    let blob = blob(ctx, kind, id, at)?;
    if blob.kind != kind {
        return Err(corrupt(
            kind,
            id.digest(),
            format!("the blob is a {}", blob.kind),
        ));
    }
    Ok(blob.body)
}

pub(crate) fn decoded<T: BorshDeserialize>(
    kind: &str,
    id: &BlobId,
    body: &[u8],
) -> Result<T, Error> {
    abi::decode(body).map_err(|refusal| corrupt(kind, id.digest(), refusal.sentence))
}

fn get<T: BorshDeserialize>(ctx: &QueryCtx, kind: &str, id: &BlobId, at: At) -> Result<T, Error> {
    decoded(kind, id, &body(ctx, kind, id, at)?)
}

pub(crate) fn file_at(ctx: &QueryCtx, id: &BlobId, at: At) -> Result<FileObj, Error> {
    get(ctx, FILE, id, at)
}

pub(crate) fn spans(
    ctx: &QueryCtx,
    id: &BlobId,
    offset: u64,
    len: u64,
) -> Result<Option<Spans>, Error> {
    let Some(blob) = ctx.blob_get(*id).filter(|blob| blob.kind == FILE) else {
        return Ok(None);
    };
    let file: FileObj = decoded(FILE, id, &blob.body)?;
    let spans = (spans_of(&file, offset, len))
        .map_err(|index| corrupt(FILE, id.digest(), format!("a file lacks chunk {index}")))?;
    Ok(Some(Spans {
        size: file.size,
        meta: file.meta,
        spans,
    }))
}

/// The folders one question or one commit reads, each once: the paths it names share those above
/// them.
pub(crate) struct Folders<'a> {
    ctx: &'a QueryCtx,
    read: RefCell<BTreeMap<BlobId, Folder<'a>>>,
    newly_read: Rc<Cell<Read>>,
}

impl<'a> Folders<'a> {
    pub(crate) fn of(ctx: &'a QueryCtx) -> Self {
        Folders {
            ctx,
            read: RefCell::default(),
            newly_read: Rc::default(),
        }
    }

    pub(crate) fn empty(&self) -> Folder<'a> {
        Folder::empty(self.ctx)
    }

    /// What was read of them since this was last asked.
    pub(crate) fn newly_read(&self) -> Read {
        self.newly_read.take()
    }

    pub(crate) fn at(&self, id: &BlobId, at: At) -> Result<Folder<'a>, Error> {
        if let Some(folder) = self.read.borrow().get(id) {
            return Ok(folder.clone());
        }
        let folder = Folder::read_counted(self.ctx, id, at, self.newly_read.clone())?;
        self.read.borrow_mut().insert(*id, folder.clone());
        Ok(folder)
    }

    pub(crate) fn above(
        &self,
        root: &BlobId,
        path: &[String],
        at: At,
    ) -> Result<Option<(Folder<'a>, String)>, Error> {
        let Some((name, folders)) = path.split_last() else {
            return Ok(None);
        };
        let mut folder = self.at(root, at)?;
        for name in folders {
            let Some(Node::Dir { tree, .. }) = folder.node(name)? else {
                return Ok(None);
            };
            folder = self.at(&tree, at)?;
        }
        Ok(Some((folder, name.clone())))
    }

    pub(crate) fn node(
        &self,
        root: &BlobId,
        path: &[String],
        at: At,
    ) -> Result<Option<Node>, Error> {
        match self.above(root, path, at)? {
            Some((folder, name)) => folder.node(&name),
            None => Ok(None),
        }
    }
}

pub(crate) fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK_SIZE)
}

pub(crate) fn check_chunks(ctx: &QueryCtx, size: u64, chunks: &[BlobId]) -> Result<(), Error> {
    let expected = chunk_count(size);
    if chunks.len() as u64 != expected {
        return Err(invalid(format!(
            "a file of {size} bytes is {expected} chunks, not {}",
            chunks.len()
        )));
    }
    for (index, id) in chunks.iter().enumerate() {
        digest(id)?;
        let Some(header) = ctx.blob_stat(*id) else {
            return Err(ctx.env().unheld("chunk", *id));
        };
        if header.kind != CHUNK {
            return Err(invalid(format!(
                "{} is a {} blob, not a chunk: upload the data as a chunk blob",
                abi::hex(id.digest()),
                header.kind
            )));
        }
        let want = chunk_len(size, index as u64);
        if header.len != want {
            return Err(invalid(format!(
                "chunk {index} of a {size}-byte file is {want} bytes, not {}",
                header.len
            )));
        }
    }
    Ok(())
}

pub(crate) fn read(
    ctx: &QueryCtx,
    file: &FileObj,
    offset: u64,
    len: u64,
) -> Result<Vec<u8>, Error> {
    let pieces = (spans_of(file, offset, len))
        .map_err(|index| corrupt(FILE, &[], format!("a file lacks chunk {index}")))?;
    let mut bytes = Vec::new();
    for Span { blob, from, len } in pieces {
        let piece = ctx
            .blob_read_stowed(blob, from, len)?
            .ok_or_else(|| corrupt(CHUNK, blob.digest(), "the network holds no such chunk"))?;
        if piece.len() as u64 != len {
            return Err(corrupt(
                CHUNK,
                blob.digest(),
                "the chunk is shorter than its file says",
            ));
        }
        bytes.extend_from_slice(&piece);
    }
    Ok(bytes)
}
