//! Blobs a view reads by id with `blob.get`: a file's picture named by its chunks, and a file's
//! bytes read as pieces of its chunks.
use program::abi::{self, BlobId};

use crate::Host;
use crate::host::{Error, malformed};
use crate::methods::BlobGet;

pub fn blob_get_id(blob: &BlobId) -> String {
    let hash = match blob {
        BlobId::Sha256(_) => "sha256",
        BlobId::Sha1(_) => "sha1",
    };
    format!("{hash}:{}", abi::hex(blob.digest()))
}

// A file's picture: each chunk's id as `blob.get` takes it, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub blobs: Vec<String>,
    pub size: (u32, u32),
}

pub async fn read_blob(host: &Host, blob: &BlobId) -> Result<Vec<u8>, Error> {
    let bytes = host.ask::<BlobGet>(blob_get_id(blob)).await?;
    bytes.ok_or_else(|| malformed(format!("blob {} is not held", blob_get_id(blob))))
}

pub async fn read_pieces(
    host: &Host,
    pieces: impl IntoIterator<Item = (BlobId, u64, u64)>,
) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    for (blob, within, take) in pieces {
        let chunk = read_blob(host, &blob).await?;
        let span = usize::try_from(within)
            .ok()
            .zip(usize::try_from(within + take).ok());
        let piece = span.and_then(|(from, to)| chunk.get(from..to));
        let piece = piece.ok_or_else(|| {
            malformed(format!(
                "blob {} is shorter than its file says",
                blob_get_id(&blob)
            ))
        })?;
        bytes.extend_from_slice(piece);
    }
    Ok(bytes)
}

pub async fn picture_in_chunks(
    host: &Host,
    chunks: &[BlobId],
    shows: crate::file_preview::Shows,
) -> Result<Option<Picture>, Error> {
    let Some(first) = chunks.first() else {
        return Ok(None);
    };
    let first = read_blob(host, first).await?;
    let drawn = crate::file_preview::drawn_format(&first, shows).is_some();
    let size = drawn
        .then(|| crate::picture::picture_size(&first))
        .flatten();
    Ok(size.map(|size| Picture {
        blobs: chunks.iter().map(blob_get_id).collect(),
        size,
    }))
}
