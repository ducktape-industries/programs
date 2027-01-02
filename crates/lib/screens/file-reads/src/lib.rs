//! A file's bytes as a view reads them: files says which blobs hold the file (`files` trait, `Held`), and
//! the node hands those blobs over (`blob.get`). The way up, of a file a person picked, is `picked`, and who
//! writes a path is `writers`.
pub mod picked;
pub mod writers;

use std::future::Future;

use error::code;
use files_trait::{BlobId, EntryInfo, Held, Node, Snapshot, ask};
use view::Host;
use view::file_preview::{Shows, drawn_format};
use view::host::{Error, malformed};
use view::picture::picture_size;
use view::pictures::{Picture, blob_get_id, picture_in_chunks, read_pieces};

/// What stands at a path now, through its links.
pub async fn stands(host: &Host, path: &str) -> Result<Option<EntryInfo>, Error> {
    let path = path.to_owned();
    Ok(host.query(ask::Stands { path }).await?.entry)
}

/// The file at a path now, through its links; none where none stands there.
pub async fn at(host: &Host, path: &str) -> Result<Option<BlobId>, Error> {
    let entry = stands(host, path).await?;
    Ok(entry.and_then(|entry| match entry.node {
        Node::File { file, .. } => Some(file),
        Node::Dir { .. } | Node::Symlink { .. } => None,
    }))
}

pub async fn whole(host: &Host, file: &BlobId) -> Result<Held, Error> {
    let held = host.query(ask::Held { file: *file }).await?;
    held.ok_or_else(|| malformed(format!("file {} is not held", blob_get_id(file))))
}

/// The bytes of `held` from `offset`, as many as `len` or up to its end.
pub async fn within(host: &Host, held: &Held, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
    let end = offset.saturating_add(len);
    let mut start = 0;
    let mut pieces = Vec::new();
    for piece in &held.pieces {
        let from = offset.saturating_sub(start).min(piece.len);
        let to = end.saturating_sub(start).min(piece.len);
        if from < to {
            pieces.push((piece.blob, from, to - from));
        }
        start += piece.len;
    }
    read_pieces(host, pieces).await
}

pub async fn range(host: &Host, file: &BlobId, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
    let held = whole(host, file).await?;
    within(host, &held, offset, len).await
}

pub async fn bytes(host: &Host, file: &BlobId) -> Result<Vec<u8>, Error> {
    range(host, file, 0, u64::MAX).await
}

/// How many of a picture's first bytes its sides are looked for in: a PNG, a GIF, a WebP and a BMP say
/// them in the first thirty, and a JPEG behind what its camera wrote, mostly a thousand or two.
const HEAD: u64 = 4096;

/// What a file's first bytes say of the picture in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sides {
    /// How wide and high it is drawn.
    Of((u32, u32)),
    /// It holds no picture the host draws.
    NoPicture,
    /// They end before they say, or files hands on no byte of it: it let go of that snapshot, or runs
    /// code from before the question. Its first chunk says.
    Unsaid,
}

/// The sides of the picture at a path, as it stood in a snapshot or as it stands now, by its first bytes
/// alone. The picture itself is for the host to read, which does as it comes near to being seen, so one
/// that nobody scrolls to is never fetched.
pub async fn sides(
    host: &Host,
    path: &str,
    at: Option<Snapshot>,
    shows: Shows,
) -> Result<Sides, Error> {
    let path = path.to_owned();
    let begins = match host
        .query(ask::Begins {
            path,
            at,
            len: HEAD,
        })
        .await
    {
        Ok(begins) => begins,
        Err(refusal) if is_unsaid(&refusal) => return Ok(Sides::Unsaid),
        Err(refusal) => return Err(refusal),
    };
    let drawn = drawn_format(&begins.bytes, shows).and_then(|_| picture_size(&begins.bytes));
    Ok(match drawn {
        Some(sides) => Sides::Of(sides),
        None if begins.ends => Sides::NoPicture,
        None => Sides::Unsaid,
    })
}

fn is_unsaid(refusal: &Error) -> bool {
    [code::NOT_FOUND, code::UNSUPPORTED].contains(&refusal.code.as_str())
}

/// The picture a file's blobs hold, where its first bytes said its `sides` or else its first chunk does.
pub async fn picture_of(
    host: &Host,
    blobs: &[BlobId],
    sides: Sides,
    shows: Shows,
) -> Result<Option<Picture>, Error> {
    let size = match sides {
        Sides::Of(size) => size,
        Sides::NoPicture => return Ok(None),
        Sides::Unsaid => return picture_in_chunks(host, blobs, shows).await,
    };
    let blobs = blobs.iter().map(blob_get_id).collect();
    Ok(Some(Picture { blobs, size }))
}

/// The picture at a path, whose file's id `file` comes to: both are asked for at once.
pub async fn picture(
    host: &Host,
    path: &str,
    at: Option<Snapshot>,
    shows: Shows,
    file: impl Future<Output = Result<Option<BlobId>, Error>>,
) -> Result<Option<Picture>, Error> {
    let held = async {
        match file.await? {
            Some(file) => whole(host, &file).await.map(Some),
            None => Ok(None),
        }
    };
    let (held, sides) = futures::join!(held, sides(host, path, at, shows));
    match held? {
        Some(held) => picture_of(host, &held.blobs(), sides?, shows).await,
        None => Ok(None),
    }
}
