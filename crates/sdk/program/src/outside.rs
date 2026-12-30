//! A placed program's request to a server outside, which its halo sends. That server may send
//! without end, so its answer is read piece by piece, and whole no further than a block carries.
use abi::BLOCK_BYTES;
use abi::open::Open;
use abi::role::halo::http::{Head, Opened, Pace, Response, While};
use abi::role::halo::{HTTP_NEXT, HTTP_OPEN, HTTP_PACE, HTTP_WHILE};

use crate::{Ctx, Error, capacity, code, wrong_state};

impl Ctx {
    pub async fn http(&self, head: &Head, body: &[u8]) -> Result<Response, Error> {
        let Opened {
            status,
            headers,
            stream,
        } = self.http_open(head, body).await?;
        let body = self.http_rest(stream).await?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }

    pub async fn http_open(&self, head: &Head, body: &[u8]) -> Result<Opened, Error> {
        self.call(HTTP_OPEN, &(head, body)).await
    }

    /// [`Ctx::http_open`] for as long as `row`, which this run has read, stands: once it is gone the halo
    /// lets the request go, and this, or the next piece of its stream, is refused `stale`. A halo that
    /// doesn't know of this yet opens it to its end.
    pub async fn http_open_while(
        &self,
        row: &While,
        head: &Head,
        body: &[u8],
    ) -> Result<Opened, Error> {
        match self.call(HTTP_WHILE, &(row, head, body)).await {
            Err(error) if error.code == code::UNSUPPORTED => self.http_open(head, body).await,
            opened => opened,
        }
    }

    pub async fn http_next(&self, stream: u64) -> Result<Option<Vec<u8>>, Error> {
        self.call(HTTP_NEXT, &stream).await
    }

    /// How long after it was asked for an open stream began to answer, and the newest piece of it came.
    pub async fn http_pace(&self, stream: u64) -> Result<Pace, Error> {
        let pace: Open<Pace> = self.call(HTTP_PACE, &stream).await?;
        pace.read()
            .ok_or_else(|| wrong_state("the halo answered a pace that does not read"))
    }

    /// What the stream still sends, to its end; refused once that is more than a block carries.
    pub async fn http_rest(&self, stream: u64) -> Result<Vec<u8>, Error> {
        let mut rest = Vec::new();
        while let Some(piece) = self.http_next(stream).await? {
            rest.extend(piece);
            if rest.len() > BLOCK_BYTES {
                return Err(capacity(format!(
                    "the answer goes on past {BLOCK_BYTES} bytes, more than a block carries"
                )));
            }
        }
        Ok(rest)
    }
}
