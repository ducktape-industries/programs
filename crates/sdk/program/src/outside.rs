//! A placed program's request to a server outside, which its halo sends. That server may send
//! without end, so its answer is read piece by piece, and whole no further than a block carries.
use abi::BLOCK_BYTES;
use abi::role::halo::http::{Head, Opened, Response};
use abi::role::halo::{HTTP_NEXT, HTTP_OPEN};

use crate::{Ctx, Error, capacity};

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

    pub async fn http_next(&self, stream: u64) -> Result<Option<Vec<u8>>, Error> {
        self.call(HTTP_NEXT, &stream).await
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
