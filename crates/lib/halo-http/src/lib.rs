//! One HTTP exchange on the stream of a placed program's lane: the body asked, read to its end, and the
//! answer framed as halo's door reads it (a u32 little-endian length, the borsh HttpAnswer, the body).
//! halo drops the run as the exchange ends, so what a run still does once it wrote comes before `finish`.
use abi::role::halo::{HttpAnswer, LANE, LaneAsk, StreamId};
use program::{Ctx, Error};
use serde_json::Value;

/// Text as a path or a form spells it, each `%` and two hex digits the byte they name.
pub fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|hex| hex.iter().all(u8::is_ascii_hexdigit))
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, Vec<u8>)>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn empty(status: u16) -> Answer {
        Answer {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn typed(status: u16, content_type: &str, body: Vec<u8>) -> Answer {
        Answer {
            body,
            ..Answer::empty(status)
        }
        .with("content-type", content_type)
    }

    pub fn json(status: u16, value: &Value) -> Answer {
        Answer::typed(status, "application/json", value.to_string().into_bytes())
    }

    pub fn html(status: u16, page: String) -> Answer {
        Answer::typed(status, "text/html; charset=utf-8", page.into_bytes())
    }

    pub fn redirect(location: &str) -> Answer {
        Answer::empty(302).with("location", location)
    }

    pub fn with(mut self, name: &str, value: &str) -> Answer {
        self.headers
            .push((name.to_owned(), value.as_bytes().to_vec()));
        self
    }
}

pub fn framed(answer: Answer) -> Vec<u8> {
    let head = abi::encode(&HttpAnswer {
        status: answer.status,
        headers: answer.headers,
    });
    let mut bytes = (head.len() as u32).to_le_bytes().to_vec();
    bytes.extend(head);
    bytes.extend(answer.body);
    bytes
}

async fn lane(ctx: &Ctx, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LANE, abi::encode(ask)).await
}

pub async fn body(ctx: &Ctx, stream: StreamId) -> Result<Vec<u8>, Error> {
    let body = body_within(ctx, stream, usize::MAX).await?;
    Ok(body.unwrap_or_default())
}

/// The body asked, or none once it is longer than `most` bytes, the rest unread.
pub async fn body_within(
    ctx: &Ctx,
    stream: StreamId,
    most: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut body = Vec::new();
    loop {
        let bytes = lane(ctx, &LaneAsk::Read { stream }).await?;
        if bytes.is_empty() {
            return Ok(Some(body));
        }
        body.extend(bytes);
        if body.len() > most {
            return Ok(None);
        }
    }
}

pub async fn write(ctx: &Ctx, stream: StreamId, answer: Answer) -> Result<(), Error> {
    let bytes = framed(answer);
    lane(ctx, &LaneAsk::Write { stream, bytes }).await.map(drop)
}

pub async fn finish(ctx: &Ctx, stream: StreamId) -> Result<(), Error> {
    lane(ctx, &LaneAsk::Finish { stream }).await.map(drop)
}

pub async fn answer(ctx: &Ctx, stream: StreamId, answer: Answer) -> Result<(), Error> {
    write(ctx, stream, answer).await?;
    finish(ctx, stream).await
}

#[test]
fn a_path_reads_as_it_was_written_before_it_was_spelled() {
    assert_eq!(percent_decoded("a%2Bb%40c%"), "a+b@c%");
    assert_eq!(percent_decoded("%EA%B0%80%zz"), "가%zz");
}
