//! A file's bytes as a view reads them: files says which blobs hold the file (`files` trait, `Held`), and
//! the node hands those blobs over (`blob.get`). The way up, of a file a person picked, is `picked`, and who
//! writes a path is `writers`.
pub mod picked;
pub mod writers;

use files_trait::{BlobId, EntryInfo, Held, Node, ask};
use view::Host;
use view::host::{Error, malformed};
use view::pictures::{blob_get_id, read_pieces};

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
