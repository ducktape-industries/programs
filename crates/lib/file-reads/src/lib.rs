//! A file's bytes as a view reads them: files says which blobs hold the range (`Spans`), and the
//! node hands those blobs over (`blob.get`). How files cuts a file is never read here. The way up, of
//! a file a person picked, is `picked`.
pub mod picked;

use files_contract::{BlobId, Spans, ask};
use view::Host;
use view::host::{Error, malformed};
use view::pictures::{blob_get_id, read_pieces};

pub async fn spans(host: &Host, file: &BlobId, offset: u64, len: u64) -> Result<Spans, Error> {
    let asked = ask::Spans {
        file: *file,
        offset,
        len,
    };
    let held = host.query(asked).await?;
    held.ok_or_else(|| malformed(format!("file {} is not held", blob_get_id(file))))
}

pub async fn whole(host: &Host, file: &BlobId) -> Result<Spans, Error> {
    spans(host, file, 0, u64::MAX).await
}

pub async fn held(host: &Host, spans: &Spans) -> Result<Vec<u8>, Error> {
    let pieces = (spans.spans.iter()).map(|span| (span.blob, span.from, span.len));
    read_pieces(host, pieces).await
}

pub async fn range(host: &Host, file: &BlobId, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
    let spans = spans(host, file, offset, len).await?;
    held(host, &spans).await
}

pub async fn bytes(host: &Host, file: &BlobId) -> Result<Vec<u8>, Error> {
    range(host, file, 0, u64::MAX).await
}

pub fn blobs(spans: &Spans) -> Vec<BlobId> {
    spans.spans.iter().map(|span| span.blob).collect()
}
