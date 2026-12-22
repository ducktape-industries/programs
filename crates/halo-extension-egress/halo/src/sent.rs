//! One elected request, answered by the node's catalog or sent by HTTP whole or streamed.
use abi::role::halo::http::{Head, Opened, Response};
use abi::role::halo::{HTTP as FETCH, HTTP_NEXT, HTTP_OPEN};
use egress_contract::{
    Answer, Delivery, Endpoint, Event, HTTP, Op, Request, RequestRow, StreamEnd,
};
use program::{Ctx, Error};

use crate::stream::Splitter;
use crate::submit;

const EVENT_STREAM: &str = "text/event-stream";
pub(crate) const BROKEN: &str = "stream_broken";

const HOP_BY_HOP: [&str; 8] = [
    "connection",
    "proxy-connection",
    "keep-alive",
    "te",
    "transfer-encoding",
    "upgrade",
    "proxy-authenticate",
    "proxy-authorization",
];

pub(crate) fn end_to_end(headers: Vec<(String, String)>) -> Vec<(String, String)> {
    let named: Vec<String> = headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, value)| value.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .collect();
    headers
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_ascii_lowercase();
            let hop = HOP_BY_HOP.contains(&name.as_str()) || named.contains(&name);
            !hop
        })
        .collect()
}

pub(crate) fn event_stream((name, value): &(String, String)) -> bool {
    let media = value.split(';').next().unwrap_or_default().trim();
    name.eq_ignore_ascii_case("content-type") && media.eq_ignore_ascii_case(EVENT_STREAM)
}

pub(crate) fn joined(base: &str, target: &str) -> String {
    format!("{}{target}", base.trim_end_matches('/'))
}

fn said(error: Error) -> String {
    error.message
}

fn endpoint_of(ctx: &Ctx, row: &RequestRow) -> Result<Option<Endpoint>, Error> {
    match &row.request {
        Request::Http { service, .. } if service.as_str() != HTTP => {
            egress::placed_endpoint(ctx, service)
        }
        _ => Ok(None),
    }
}

fn prepared(
    ctx: &Ctx,
    row: &RequestRow,
    endpoint: Option<&Endpoint>,
) -> Result<(Head, Vec<u8>), String> {
    let Request::Http {
        service,
        head,
        body,
    } = &row.request
    else {
        return Err(format!(
            "{} is not sent over http: its own extension answers it",
            row.request.service()
        ));
    };
    let head = match service.as_str() {
        HTTP => {
            head.check_url().map_err(|refusal| refusal.sentence)?;
            head.clone()
        }
        named => {
            head.check_path().map_err(|refusal| refusal.sentence)?;
            let Some(Endpoint {
                base: Some(base), ..
            }) = endpoint
            else {
                return Err(format!("{named} names no base to send its requests under"));
            };
            Head {
                target: joined(base, &head.target),
                ..head.clone()
            }
        }
    };
    Ok((head, parts(ctx, body).map_err(said)?))
}

pub(crate) fn parts(ctx: &Ctx, body: &[abi::BlobId]) -> Result<Vec<u8>, Error> {
    let mut bytes = Vec::new();
    for part in body {
        let Some(blob) = ctx.blob_get(*part) else {
            return Err(program::not_found(format!(
                "part {} is not held on this node",
                abi::hex(part.digest())
            )));
        };
        bytes.extend(blob.body);
    }
    Ok(bytes)
}

async fn failed(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    let answer = Answer::Failed(reason);
    submit(ctx, &Op::Answer { id, answer }).await
}

pub(crate) async fn answered(ctx: &Ctx, row: RequestRow) -> Result<(), Error> {
    let endpoint = match endpoint_of(ctx, &row) {
        Ok(endpoint) => endpoint,
        Err(error) => return failed(ctx, row.id, said(error)).await,
    };
    let base = endpoint
        .as_ref()
        .and_then(|endpoint| endpoint.base.as_deref());
    if base == Some(egress_contract::CATALOG_BASE) {
        let reply = crate::catalog::read(ctx, &row).await.map_err(said);
        return answer(ctx, row.id, reply).await;
    }
    let (head, body) = match prepared(ctx, &row, endpoint.as_ref()) {
        Ok(prepared) => prepared,
        Err(reason) => return failed(ctx, row.id, reason).await,
    };
    let asked = abi::encode(&(head, body));
    match row.delivery {
        Delivery::Whole | Delivery::Named { .. } => whole(ctx, row.id, asked).await,
        Delivery::Events { .. } | Delivery::Batches { .. } => streamed(ctx, row.id, asked).await,
    }
}

async fn whole(ctx: &Ctx, id: u64, asked: Vec<u8>) -> Result<(), Error> {
    answer(ctx, id, fetched(ctx, asked).await).await
}

async fn answer(ctx: &Ctx, id: u64, reply: Result<Response, String>) -> Result<(), Error> {
    let answer = match reply {
        Ok(response) => Answer::Output(abi::encode(&response)),
        Err(reason) => Answer::Failed(reason),
    };
    submit(ctx, &Op::Answer { id, answer }).await
}

async fn fetched(ctx: &Ctx, asked: Vec<u8>) -> Result<Response, String> {
    let answer = ctx.call_raw(FETCH, asked).await.map_err(said)?;
    let mut response: Response = abi::decode(&answer).map_err(|fault| fault.sentence)?;
    response.headers = end_to_end(response.headers);
    Ok(response)
}

async fn next(ctx: &Ctx, stream: u64) -> Result<Option<Vec<u8>>, String> {
    let answer = (ctx.call_raw(HTTP_NEXT, abi::encode(&stream)).await).map_err(said)?;
    abi::decode(&answer).map_err(|fault| fault.sentence)
}

async fn drained(ctx: &Ctx, stream: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    while let Some(chunk) = next(ctx, stream).await? {
        body.extend(chunk);
    }
    Ok(body)
}

pub(crate) fn numbered(id: u64, from: u64, events: Vec<Vec<u8>>) -> Vec<Event> {
    (from..)
        .zip(events)
        .map(|(seq, data)| Event { id, seq, data })
        .collect()
}

async fn streamed(ctx: &Ctx, id: u64, asked: Vec<u8>) -> Result<(), Error> {
    let opened = match ctx.call_raw(HTTP_OPEN, asked).await {
        Ok(answer) => abi::decode::<Opened>(&answer).map_err(|fault| fault.sentence),
        Err(error) => Err(said(error)),
    };
    let Opened {
        status,
        headers,
        stream,
    } = match opened {
        Ok(opened) => opened,
        Err(reason) => return failed(ctx, id, reason).await,
    };
    let headers = end_to_end(headers);
    if !headers.iter().any(event_stream) {
        let answer = match drained(ctx, stream).await {
            Ok(body) => Answer::Output(abi::encode(&Response {
                status,
                headers,
                body,
            })),
            Err(reason) => Answer::Failed(reason),
        };
        return submit(ctx, &Op::Answer { id, answer }).await;
    }
    let mut splitter = Splitter::default();
    let mut sent = 0;
    let end = loop {
        let (events, ended) = match next(ctx, stream).await {
            Ok(Some(chunk)) => (splitter.push(&chunk), None),
            Ok(None) => {
                let complete = StreamEnd::Complete {
                    status,
                    headers: headers.clone(),
                };
                (std::mem::take(&mut splitter).finish(), Some(complete))
            }
            Err(_) => {
                let cut = StreamEnd::Cut {
                    reason: BROKEN.to_owned(),
                };
                (Vec::new(), Some(cut))
            }
        };
        if !events.is_empty() {
            let events = numbered(id, sent, events);
            sent += events.len() as u64;
            submit(ctx, &Op::Events(events)).await?;
        }
        if let Some(end) = ended {
            break end;
        }
    };
    let ended = Op::EndStream {
        id,
        events: sent,
        end,
    };
    submit(ctx, &ended).await
}
