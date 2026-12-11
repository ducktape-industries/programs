//! How a call answers, in the wire harness reads from a streamed tool: an http response whole, or
//! `alive` events and then one `ended` or `refused` event, each `event:` and `data:` lines, ended
//! by an empty event-stream response; each goes to the chain as this node's op.
use abi::role::halo::http::Response;
use contract::{Answer, End, Event, Op};
use program::{Ctx, Error};
use serde_json::{Value, json};

use crate::hosted;

const EVENT_STREAM: &str = "text/event-stream";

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

    pub(crate) fn json(value: &Value) -> Whole {
        Whole::bytes("application/json", value.to_string().into_bytes())
    }

    pub(crate) fn refused(refused: &Refused) -> Whole {
        Whole {
            status: refused.status,
            ..Whole::json(&json!({ "error": refused.error }))
        }
    }
}

pub(crate) fn event(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n")
}

pub(crate) fn response(status: u16, media: &str, body: Vec<u8>) -> Response {
    Response {
        status,
        headers: vec![("content-type".to_owned(), media.to_owned())],
        body,
    }
}

pub(crate) fn said(whole: &Whole) -> (&'static str, Value) {
    let read: Option<Value> = serde_json::from_slice(&whole.body).ok();
    match (200..300).contains(&whole.status) {
        true => {
            let text = || json!(String::from_utf8_lossy(&whole.body));
            ("ended", read.unwrap_or_else(text))
        }
        false => {
            let error = read
                .and_then(|body| body.get("error").cloned())
                .unwrap_or(Value::Null);
            ("refused", json!({ "status": whole.status, "error": error }))
        }
    }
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

    pub(crate) async fn resumed(
        ctx: &Ctx,
        id: u64,
        streamed: bool,
        seq: u64,
        command: u64,
    ) -> Result<Answering, Error> {
        let mut answering = Answering { id, streamed, seq };
        if streamed {
            answering
                .sent(ctx, "alive", &json!({ "id": command }))
                .await?;
        }
        Ok(answering)
    }

    pub(crate) async fn sent(&mut self, ctx: &Ctx, name: &str, data: &Value) -> Result<(), Error> {
        let event = Event {
            id: self.id,
            seq: self.seq,
            data: event(name, data).into_bytes(),
        };
        hosted::submit(ctx, &Op::Events(vec![event])).await?;
        self.seq += 1;
        Ok(())
    }

    pub(crate) async fn ended(self, ctx: &Ctx) -> Result<(), Error> {
        let end = Op::End {
            id: self.id,
            events: self.seq,
            end: End::Complete(abi::encode(&response(200, EVENT_STREAM, Vec::new()))),
        };
        hosted::submit(ctx, &end).await
    }

    pub(crate) async fn whole(mut self, ctx: &Ctx, whole: &Whole) -> Result<(), Error> {
        if !self.streamed {
            let answered = response(whole.status, &whole.media, whole.body.clone());
            let op = Op::Answer {
                id: self.id,
                answer: Answer::Output(abi::encode(&answered)),
            };
            return hosted::submit(ctx, &op).await;
        }
        let (name, data) = said(whole);
        self.sent(ctx, name, &data).await?;
        self.ended(ctx).await
    }
}
