//! Blobs a view reads by id with `blob.get`: an avatar kept for as long as the view holds the
//! entity, a file's picture named by its chunks, and a file's bytes read as pieces of its chunks.
use std::collections::BTreeMap;
use std::sync::Arc;

use program::abi::{self, BlobId};

use crate::host::{Error, malformed};
use crate::methods::BlobGet;
use crate::{Context, Host, Image, Task};

// An entity (`cx.new(|_| Pictures::default())`): a view asks it for each
// picture it draws, and redraws when one lands.
#[derive(Default)]
pub struct Pictures {
    held: BTreeMap<BlobId, Option<Arc<Image>>>,
    reading: BTreeMap<BlobId, Task<()>>,
}

impl Pictures {
    // The picture `blob` holds, once read. `None` while it is read, and for
    // a blob the node holds none of, one that is no picture the app draws,
    // or a read the host refused. The first ask of an id reads it, and
    // notifies once it lands.
    pub fn get(&mut self, blob: &BlobId, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if let Some(picture) = self.held.get(blob) {
            return picture.clone();
        }
        if self.reading.contains_key(blob) {
            return None;
        }
        let ask = cx.host().ask::<BlobGet>(blob_get_id(blob));
        let id = *blob;
        let task = cx.spawn(async move |this, cx| {
            let picture = ask.await.ok().flatten().and_then(|bytes| {
                let format = crate::picture::picture_format(&bytes)?;
                Some(Arc::new(Image::from_bytes(format, bytes)))
            });
            let _ = this.update(cx, |pictures, cx| {
                pictures.reading.remove(&id);
                pictures.held.insert(id, picture);
                cx.notify();
            });
        });
        self.reading.insert(id, task);
        None
    }
}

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
