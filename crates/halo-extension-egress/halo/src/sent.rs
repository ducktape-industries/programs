//! One elected request, answered by the node's catalog or sent by HTTP whole or streamed. A server
//! may send without end, so a stream is cut where a single event is more than a block carries. The halo
//! lets a request go once the chain ended it, and then there is nobody left to answer.
use abi::role::halo::http::{Head, Opened, Response};
use egress_contract::{
    Answer, Delivery, Endpoint, Event, HTTP, Op, Request, RequestRow, StreamEnd,
};
use program::log::Text;
use program::{Ctx, Error, EventSplitter, log};

use crate::submit;

const EVENT_STREAM: &str = "text/event-stream";
pub(crate) const BROKEN: &str = "stream_broken";
pub(crate) const EVENT_TOO_LONG: &str = "stream_event_too_long";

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
            head.check().map_err(|refusal| refusal.sentence)?;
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
    log!(ctx, "nothing came of the request", request = id);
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
    let of_the_node = match base {
        Some(egress_contract::CATALOG_BASE) => Some(crate::catalog::read(ctx, &row).await),
        Some(egress_contract::HEALTH_BASE) => Some(crate::health::read(ctx, &row).await),
        _ => None,
    };
    if let Some(reply) = of_the_node {
        return answer(ctx, row.id, reply.map_err(said)).await;
    }
    let (head, body) = match prepared(ctx, &row, endpoint.as_ref()) {
        Ok(prepared) => prepared,
        Err(reason) => return failed(ctx, row.id, reason).await,
    };
    let service = Text(row.request.service());
    log!(ctx, "sends a request", request = row.id, service = service);
    let opened = match opened(ctx, &row, &head, &body).await {
        Ok(opened) => opened,
        Err(error) => return broke(ctx, &row, error).await,
    };
    log!(
        ctx,
        "the server answers",
        request = row.id,
        status = opened.status
    );
    let events = opened.headers.iter().any(event_stream);
    match row.delivery {
        Delivery::Events { .. } | Delivery::Batches { .. } if events => {
            streamed(ctx, &row, opened).await
        }
        _ => match whole(ctx, opened).await {
            Ok(response) => answer(ctx, row.id, Ok(response)).await,
            Err(error) => broke(ctx, &row, error).await,
        },
    }
}

async fn broke(ctx: &Ctx, row: &RequestRow, error: Error) -> Result<(), Error> {
    match egress::placed_still_mine(ctx, row)? {
        true => failed(ctx, row.id, said(error)).await,
        false => {
            log!(ctx, "the network ended the request", request = row.id);
            Ok(())
        }
    }
}

async fn answer(ctx: &Ctx, id: u64, reply: Result<Response, String>) -> Result<(), Error> {
    let answer = match reply {
        Ok(response) => Answer::Output(abi::encode(&response)),
        Err(reason) => Answer::Failed(reason),
    };
    submit(ctx, &Op::Answer { id, answer }).await
}

async fn opened(ctx: &Ctx, row: &RequestRow, head: &Head, body: &[u8]) -> Result<Opened, Error> {
    let mut opened = egress::placed_http_open(ctx, &row.node, row.id, head, body).await?;
    opened.headers = end_to_end(opened.headers);
    Ok(opened)
}

async fn whole(ctx: &Ctx, opened: Opened) -> Result<Response, Error> {
    let body = ctx.http_rest(opened.stream).await?;
    Ok(Response {
        status: opened.status,
        headers: opened.headers,
        body,
    })
}

pub(crate) fn numbered(id: u64, from: u64, events: Vec<Vec<u8>>) -> Vec<Event> {
    (from..)
        .zip(events)
        .map(|(seq, data)| Event { id, seq, data })
        .collect()
}

fn cut(reason: &str) -> StreamEnd {
    StreamEnd::Cut {
        reason: reason.to_owned(),
    }
}

async fn streamed(ctx: &Ctx, row: &RequestRow, opened: Opened) -> Result<(), Error> {
    let id = row.id;
    let Opened {
        status,
        headers,
        stream,
    } = opened;
    let mut splitter = EventSplitter::default();
    let mut sent = 0;
    let end = loop {
        let (events, ended) = match ctx.http_next(stream).await {
            Ok(Some(piece)) => match splitter.push(&piece) {
                Ok(events) => (events, None),
                Err(_) => (Vec::new(), Some(cut(EVENT_TOO_LONG))),
            },
            Ok(None) => {
                let complete = StreamEnd::Complete {
                    status,
                    headers: headers.clone(),
                };
                (std::mem::take(&mut splitter).finish(), Some(complete))
            }
            Err(_) if !egress::placed_still_mine(ctx, row)? => return Ok(()),
            Err(_) => (Vec::new(), Some(cut(BROKEN))),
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
    log!(
        ctx,
        "the server's events are over",
        request = id,
        events = sent
    );
    let ended = Op::EndStream {
        id,
        events: sent,
        end,
    };
    submit(ctx, &ended).await
}
