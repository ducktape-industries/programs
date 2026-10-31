//! A model reached through model-adapter: the ask spelled in its provider's wire (the head in the
//! frame from the header part, the body off the block path), each streamed event folded back into
//! the harness wire, and a whole answer read back, so the rest of harness reads the harness wire.
use ::program::{BlobId, Ctx, Error, ExecCtx};
use abi::role::egress::http::{self, Head, Method};
use abi::role::reads;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_adapter::{Ask, Query, Reply};
use store::Map;

use crate::state::{FRAMES, THREADS};
use crate::{Awaited, Body, Event, Frame, Wire};

const ADAPTING: Map<u64, Adapting> = Map::new("adapting/");
pub(crate) const ADAPTING_TABLE: ::program::schema::Table = ADAPTING.table();

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Adapting {
    provider: String,
    ask: Ask,
    model: String,
    next_seq: u64,
    fold: Vec<u8>,
}

pub(crate) struct Spelled {
    pub head: Head,
    pub parts: Vec<BlobId>,
    ask: Ask,
    model: String,
    streams: bool,
    ticket: Option<u64>,
}

pub(crate) enum Spelling {
    Send(Spelled),
    Known(http::Response),
}

fn asked(ctx: &ExecCtx, query: Query) -> Result<Reply, Error> {
    ctx.query::<Query, Reply>(model_adapter::PROGRAM, &query)
}

fn wrong(reply: Reply) -> Error {
    ::program::wrong_state(format!("model-adapter answered {reply:?}"))
}

pub(crate) async fn spell(
    ctx: &Ctx,
    thread: u64,
    provider: &str,
    head: &Head,
    parts: &[BlobId],
    target: &model_wire::Target,
) -> Result<Spelling, Error> {
    let provider = crate::providers::spoken(provider);
    let ask = match crate::wire::harness::awaited(head) {
        Some(Awaited::Window { name }) => Ask::Model { name },
        Some(Awaited::Summary) => Ask::Summary,
        Some(Awaited::Reply { .. }) | None => Ask::Turn,
    };
    let known = Query::Known {
        provider: provider.to_owned(),
        ask: ask.clone(),
    };
    match asked(ctx, known)? {
        Reply::Known(Some(read)) => {
            return Ok(Spelling::Known(http::Response {
                status: read.status,
                headers: Vec::new(),
                body: read.body,
            }));
        }
        Reply::Known(None) => {}
        other => return Err(wrong(other)),
    }
    let header = match (&ask, parts.first()) {
        (Ask::Model { name }, _) => {
            let open = serde_json::json!({ "model": name, "max_tokens": 0 }).to_string();
            format!("{},\"messages\":[", &open[..open.len() - 1]).into_bytes()
        }
        (_, Some(first)) => ctx.blob_get(*first).map(|blob| blob.body).ok_or_else(|| {
            ::program::wrong_state(format!("no blob {first:?} holds the request's header"))
        })?,
        (_, None) => {
            return Err(::program::wrong_state("a turn or a summary has no parts"));
        }
    };
    let model = model_of(&header);
    let target =
        serde_json::to_vec(target).map_err(|error| ::program::wrong_state(error.to_string()))?;
    let spelled = Query::Head {
        provider: provider.to_owned(),
        ask: ask.clone(),
        header,
        sealed: sealed(ctx, thread, provider)?,
        target,
    };
    let head = match asked(ctx, spelled)? {
        Reply::Head(head) => head,
        other => return Err(wrong(other)),
    };
    let (parts, ticket) = match ask {
        Ask::Model { .. } | Ask::Models => (Vec::new(), None),
        Ask::Turn | Ask::Summary => body(ctx, provider, &ask, parts).await?,
    };
    if head.streams {
        let adapting = Adapting {
            provider: provider.to_owned(),
            ask: ask.clone(),
            model: model.clone(),
            next_seq: 0,
            fold: Vec::new(),
        };
        ADAPTING.put(ctx, &thread, &adapting);
    }
    let method = match head.method.as_str() {
        "GET" => Method::Get,
        _ => Method::Post,
    };
    Ok(Spelling::Send(Spelled {
        head: Head {
            method,
            target: head.target,
            headers: head.headers,
        },
        parts,
        ask,
        model,
        streams: head.streams,
        ticket,
    }))
}

async fn body(
    ctx: &Ctx,
    provider: &str,
    ask: &Ask,
    parts: &[BlobId],
) -> Result<(Vec<BlobId>, Option<u64>), Error> {
    let query = Query::Body {
        provider: provider.to_owned(),
        ask: ask.clone(),
        parts: parts.to_vec(),
    };
    let asked = reads::Op::Read {
        target: model_adapter::PROGRAM.into(),
        query: abi::encode(&query),
    };
    let mut reading = ctx.call_raw(reads::PROGRAM, abi::encode(&asked));
    let ticket = reading.ticket()?;
    let answered = reading.await.and_then(|bytes| {
        abi::decode::<reads::Read>(&bytes).map_err(::program::kernel::error_from)
    });
    match answered {
        Ok(read) => Ok((vec![read.entry.id], Some(ticket))),
        Err(error) => {
            ctx.blob_release_lines(::program::kernel::read_line(ticket));
            Err(error)
        }
    }
}

fn model_of(header: &[u8]) -> String {
    let open = [header, b"]}"].concat();
    let read = serde_json::from_slice::<serde_json::Value>(&open).ok();
    let model = read.and_then(|value| value.get("model")?.as_str().map(str::to_owned));
    model.unwrap_or_default()
}

fn sealed(ctx: &ExecCtx, thread: u64, provider: &str) -> Result<bool, Error> {
    let Some(seq) = THREADS.get(ctx, &thread)?.and_then(|row| row.summary) else {
        return Ok(false);
    };
    let Some(Frame {
        body: Body::Compaction { wire, block },
        ..
    }) = FRAMES.get(ctx, &(thread, seq))?
    else {
        return Ok(false);
    };
    Ok(match wire {
        Wire::AnthropicMessages => provider == model_wire::anthropic::PROVIDER,
        Wire::Harness | Wire::Adapted => serde_json::from_str::<model_wire::Summarized>(&block)
            .is_ok_and(|summary| summary.sealed.is_some() && summary.lane.provider == provider),
    })
}

pub(crate) fn sent(ctx: &ExecCtx, thread: u64, spelled: &Spelled) {
    if let Some(ticket) = spelled.ticket {
        ctx.blob_release_lines(::program::kernel::read_line(ticket));
    }
    ADAPTING.remove(ctx, &thread);
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    provider: &str,
    spelled: &Spelled,
    mut response: http::Response,
) -> Result<http::Response, Error> {
    let provider = crate::providers::spoken(provider);
    let budget = Query::Budget {
        provider: provider.to_owned(),
        headers: response.headers.clone(),
    };
    match asked(ctx, budget)? {
        Reply::Budget(headers) => response.headers.extend(headers),
        other => return Err(wrong(other)),
    }
    let streamed = spelled.streams && response.status == 200 && response.body.is_empty();
    if streamed {
        return Ok(response);
    }
    let read = Query::Read {
        provider: provider.to_owned(),
        ask: spelled.ask.clone(),
        model: spelled.model.clone(),
        status: response.status,
        headers: response.headers.clone(),
        body: std::mem::take(&mut response.body),
        now: ctx.env().time / 1000,
    };
    match asked(ctx, read)? {
        Reply::Read(read) => {
            response.status = read.status;
            response.body = read.body;
            Ok(response)
        }
        other => Err(wrong(other)),
    }
}

pub(crate) fn translated(
    ctx: &ExecCtx,
    thread: u64,
    mut events: Vec<Event>,
) -> Result<Vec<Event>, Error> {
    let Some(mut adapting) = ADAPTING.get(ctx, &thread)? else {
        return Ok(events);
    };
    let mut run = Vec::new();
    for at in 0..events.len() {
        let seq = events[at].seq;
        let stream_began_again = seq == 0 && adapting.next_seq > 0;
        if stream_began_again {
            fold(ctx, &mut adapting, &mut events, &mut run)?;
            adapting.fold.clear();
            adapting.next_seq = 0;
        }
        if seq == adapting.next_seq {
            run.push(at);
            adapting.next_seq += 1;
        } else if seq < adapting.next_seq {
            events[at].data.clear();
        }
    }
    fold(ctx, &mut adapting, &mut events, &mut run)?;
    ADAPTING.put(ctx, &thread, &adapting);
    Ok(events)
}

fn fold(
    ctx: &ExecCtx,
    adapting: &mut Adapting,
    events: &mut [Event],
    run: &mut Vec<usize>,
) -> Result<(), Error> {
    if run.is_empty() {
        return Ok(());
    }
    let query = Query::Translate {
        provider: adapting.provider.clone(),
        ask: adapting.ask.clone(),
        model: adapting.model.clone(),
        fold: std::mem::take(&mut adapting.fold),
        events: run.iter().map(|at| events[*at].data.clone()).collect(),
    };
    let translated = match asked(ctx, query)? {
        Reply::Translated(translated) => translated,
        other => return Err(wrong(other)),
    };
    adapting.fold = translated.fold;
    for (at, lines) in run.drain(..).zip(translated.lines) {
        events[at].data = lines;
    }
    Ok(())
}
