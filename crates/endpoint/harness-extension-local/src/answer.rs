//! How a call answers: whole, as an http response, or, when harness asked for beats, as events
//! named `ended` or `refused` after any `alive` beats, each one `event:` and `data:` line.
use abi::role::egress::http::Response;
use program::Ctx;
use serde_json::{Value, json};

const EVENT_STREAM: &str = "text/event-stream";

/// A call refused before or while it ran, with the status it answers.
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

/// A whole answer: its status, media type and body.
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
}

pub(crate) fn event(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n")
}

pub(crate) fn sent(ctx: &Ctx, name: &str, data: &Value) {
    ctx.event(event(name, data).into_bytes());
}

fn responded(ctx: &Ctx, status: u16, media: &str, body: Vec<u8>) {
    let headers = vec![("content-type".to_owned(), media.to_owned())];
    ctx.set_return_data(abi::encode(&Response {
        status,
        headers,
        body,
    }));
}

pub(crate) fn streamed_end(ctx: &Ctx) {
    responded(ctx, 200, EVENT_STREAM, Vec::new());
}

pub(crate) fn whole(ctx: &Ctx, whole: &Whole, streamed: bool) {
    if !streamed {
        return responded(ctx, whole.status, &whole.media, whole.body.clone());
    }
    let ok = (200..300).contains(&whole.status);
    match ok {
        true => {
            let read = serde_json::from_slice(&whole.body);
            let data = read.unwrap_or_else(|_| json!(String::from_utf8_lossy(&whole.body)));
            sent(ctx, "ended", &data);
        }
        false => {
            let read: Value = serde_json::from_slice(&whole.body).unwrap_or(Value::Null);
            let error = read.get("error").cloned().unwrap_or(Value::Null);
            sent(
                ctx,
                "refused",
                &json!({ "status": whole.status, "error": error }),
            );
        }
    }
    streamed_end(ctx);
}

pub(crate) fn refused(ctx: &Ctx, refused: &Refused, streamed: bool) {
    let said = Whole {
        status: refused.status,
        ..Whole::json(&json!({ "error": refused.error }))
    };
    whole(ctx, &said, streamed);
}
