//! How a call answers, in the wire harness reads from a streamed tool: an http response whole, or
//! one `ended` or `refused` event, after a background command's `note`, ended by an empty event-stream
//! response; each goes to the chain as this node's op.
use abi::role::halo::http::Response;
use contract::{Answer, End, Event, Fault, Note, Op, Told, stream};
use program::{Ctx, Error};
use serde::Serialize;
use serde_json::json;

use crate::hosted;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) status: u16,
    pub(crate) error: String,
}

impl Refused {
    pub(crate) fn new(status: u16, error: impl Into<String>) -> Refused {
        Refused {
            status,
            error: error.into(),
        }
    }

    pub(crate) fn of(error: program::Error) -> Refused {
        let code: &str = &error.code;
        let status = match code {
            program::code::NOT_FOUND => 404,
            program::code::INVALID_INPUT => 400,
            program::code::UNAUTHORIZED => 403,
            program::code::DUPLICATE => 409,
            _ => 500,
        };
        Refused::new(status, error.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Whole {
    pub(crate) status: u16,
    pub(crate) media: String,
    pub(crate) body: Vec<u8>,
}

impl Whole {
    pub(crate) fn text(text: String) -> Whole {
        Whole::bytes("text/plain; charset=utf-8", text.into_bytes())
    }

    pub(crate) fn bytes(media: &str, body: Vec<u8>) -> Whole {
        Whole {
            status: 200,
            media: media.to_owned(),
            body,
        }
    }

    pub(crate) fn is_picture(&self) -> bool {
        self.media.starts_with("image/")
    }

    pub(crate) fn json(said: &impl Serialize) -> Whole {
        let body = serde_json::to_vec(said).unwrap_or_default();
        Whole::bytes("application/json", body)
    }

    pub(crate) fn refused(refused: &Refused) -> Whole {
        let error = refused.error.clone();
        Whole {
            status: refused.status,
            ..Whole::json(&Fault { error })
        }
    }
}

pub(crate) fn response(status: u16, media: &str, body: Vec<u8>) -> Response {
    Response {
        status,
        headers: vec![("content-type".to_owned(), media.to_owned())],
        body,
    }
}

pub(crate) fn said(whole: &Whole) -> Told {
    if (200..300).contains(&whole.status) {
        let text = || json!(String::from_utf8_lossy(&whole.body));
        return Told::Ended(serde_json::from_slice(&whole.body).unwrap_or_else(|_| text()));
    }
    let fault: Option<Fault> = serde_json::from_slice(&whole.body).ok();
    Told::Refused(contract::Refused {
        status: whole.status,
        error: fault.map(|fault| fault.error),
    })
}

pub(crate) struct Answering {
    id: u64,
    streamed: bool,
    seq: u64,
}

impl Answering {
    pub(crate) fn new(id: u64, streamed: bool) -> Answering {
        Answering {
            id,
            streamed,
            seq: 0,
        }
    }

    pub(crate) fn resumed(id: u64, streamed: bool, seq: u64) -> Answering {
        Answering { id, streamed, seq }
    }

    pub(crate) fn streams(&self) -> bool {
        self.streamed
    }

    pub(crate) async fn sent(&mut self, ctx: &Ctx, told: &Told) -> Result<(), Error> {
        let event = Event {
            id: self.id,
            seq: self.seq,
            data: told.event(),
        };
        hosted::submit(ctx, &Op::Events(vec![event])).await?;
        self.seq += 1;
        Ok(())
    }

    pub(crate) async fn noted_first(&mut self, ctx: &Ctx, note: Note) -> Result<(), Error> {
        let said_already = self.seq > 0;
        if !self.streamed | said_already {
            return Ok(());
        }
        self.sent(ctx, &Told::Note(note)).await
    }

    pub(crate) async fn ended(self, ctx: &Ctx) -> Result<(), Error> {
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Complete(stream::end()),
        };
        hosted::submit(ctx, &end).await
    }

    fn answer(&self, whole: &Whole) -> Op {
        let answered = response(whole.status, &whole.media, whole.body.clone());
        Op::Answer {
            id: self.id,
            answer: Answer::Output(abi::encode(&answered)),
        }
    }

    pub(crate) async fn whole(mut self, ctx: &Ctx, whole: &Whole) -> Result<(), Error> {
        if !self.streamed {
            return hosted::submit(ctx, &self.answer(whole)).await;
        }
        self.sent(ctx, &said(whole)).await?;
        self.ended(ctx).await
    }

    /// As `whole`, but back only once a block holds the answer.
    pub(crate) async fn landed(self, ctx: &Ctx, whole: &Whole) -> Result<(), Error> {
        if self.streamed {
            return self.whole(ctx, whole).await;
        }
        hosted::land(ctx, &self.answer(whole)).await.map(drop)
    }
}
