//! Blobs a view reads by id with `blob.get`: a file's picture named by its chunks, and a file's
//! bytes read as pieces of its chunks.
use futures::{StreamExt, TryStreamExt, stream};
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

/// Pieces of blobs, one after the other. They are asked for side by side: a file is in chunks of a
/// mebibyte, and each asked for by itself would wait for the one before it to come all the way.
pub async fn read_pieces(
    host: &Host,
    pieces: impl IntoIterator<Item = (BlobId, u64, u64)>,
) -> Result<Vec<u8>, Error> {
    /// Each is held whole until those before it are in, so not all of a large file's are.
    const AT_ONCE: usize = 16;
    let pieces = pieces.into_iter().map(|piece| read_piece(host, piece));
    let mut pieces = stream::iter(pieces).buffered(AT_ONCE);
    let mut bytes = Vec::new();
    while let Some(piece) = pieces.try_next().await? {
        bytes.extend(piece);
    }
    Ok(bytes)
}

async fn read_piece(
    host: &Host,
    (blob, within, take): (BlobId, u64, u64),
) -> Result<Vec<u8>, Error> {
    let mut chunk = read_blob(host, &blob).await?;
    let span = usize::try_from(within)
        .ok()
        .zip(usize::try_from(within + take).ok());
    let span = span.filter(|(from, to)| from <= to && *to <= chunk.len());
    let (from, to) = span.ok_or_else(|| {
        malformed(format!(
            "blob {} is shorter than its file says",
            blob_get_id(&blob)
        ))
    })?;
    chunk.truncate(to);
    chunk.drain(..from);
    Ok(chunk)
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

#[cfg(test)]
mod tests {
    use futures::FutureExt;

    use super::*;
    use crate::methods::Method;

    #[test]
    fn the_pieces_of_a_file_are_asked_for_side_by_side_and_come_in_their_order() {
        let host = Host::default();
        let chunks = [[1, 2, 3], [4, 5, 6], [7, 8, 9]];
        let blob = |first: u8| BlobId::Sha256([first; 32]);
        let pieces = [(blob(1), 1, 2), (blob(4), 0, 3), (blob(7), 0, 1)];
        let mut read = read_pieces(&host, pieces).boxed_local();
        assert!((&mut read).now_or_never().is_none());
        let asked = host.drain_outbox();
        assert_eq!(asked.len(), 3);
        for (ask, chunk) in asked.into_iter().zip(chunks).rev() {
            let chunk = BlobGet::encode_reply(&Some(chunk.to_vec()));
            host.fulfill(ask.id, Ok(chunk), true);
        }
        assert_eq!(read.now_or_never(), Some(Ok(vec![2, 3, 4, 5, 6, 7])));
    }

    #[test]
    fn a_chunk_shorter_than_its_file_says_is_told_and_not_cut() {
        let host = Host::default();
        let mut read = read_pieces(&host, [(BlobId::Sha256([1; 32]), 2, 2)]).boxed_local();
        assert!((&mut read).now_or_never().is_none());
        let [ask] = host.drain_outbox().try_into().unwrap();
        host.fulfill(
            ask.id,
            Ok(BlobGet::encode_reply(&Some(vec![1, 2, 3]))),
            true,
        );
        let said = read.now_or_never().unwrap().unwrap_err();
        assert!(said.message.contains("shorter"), "{said:?}");
    }
}
