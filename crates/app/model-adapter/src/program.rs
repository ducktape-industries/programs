//! Each query handed to model-wire's adapter steps, with the provider named by its word and the
//! fold carried as JSON bytes between calls. `Body` reads every part of a request, so a caller asks
//! it off the block path (`$reads`), and its answer is the provider's body bytes as they stand.
use ::program::{BlobId, Error, Program, QueryCtx, code};
use model_wire::adapt::{self, Folding, Provider};
use model_wire::{Failure, Request};

use crate::{Ask, Head, PROGRAM, Query, Read, Reply, Translated};

pub struct ModelAdapter;

impl Program for ModelAdapter {
    const NAME: &'static str = PROGRAM;
    type Op = ();
    type Query = Query;
    type Reply = Reply;

    fn answer(ctx: &QueryCtx, query: Query) -> Result<Vec<u8>, Error> {
        match query {
            Query::Body {
                provider,
                ask,
                parts,
            } => body(ctx, &provider, ask, &parts),
            query => Ok(abi::encode(&Self::query(ctx, query)?)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answer(query, |parts| joined(ctx, parts))
    }
}

pub fn answer(
    query: Query,
    parts: impl FnOnce(&[BlobId]) -> Result<Vec<u8>, Error>,
) -> Result<Reply, Error> {
    Ok(match query {
        Query::Head {
            provider,
            ask,
            header,
            sealed,
            target,
        } => {
            let request = request(&header, true)?;
            let target = serde_json::from_slice(&target).map_err(|error| {
                Error::new(
                    code::INVALID_INPUT,
                    format!("the target is not the harness wire's: {error}"),
                )
            })?;
            let head = adapt::head(
                provider_of(&provider)?,
                &ask_of(ask),
                &request,
                sealed,
                &target,
            )
            .map_err(refused)?;
            Reply::Head(Head {
                method: head.method,
                target: head.target,
                headers: head.headers,
                streams: head.streams,
            })
        }
        Query::Body {
            provider,
            ask,
            parts: ids,
        } => {
            let request = request(&parts(&ids)?, false)?;
            let body = adapt::body(provider_of(&provider)?, &ask_of(ask), &request);
            Reply::Body(body.map_err(refused)?)
        }
        Query::Translate {
            provider,
            ask,
            model,
            fold,
            events,
        } => {
            let provider = provider_of(&provider)?;
            let folding = folding(provider, &model, &fold)?;
            let translated = adapt::translate(provider, &ask_of(ask), folding, &events);
            let fold = serde_json::to_vec(&translated.folding)
                .map_err(|error| Error::new(code::INVALID_INPUT, error.to_string()))?;
            let lines = translated.lines.into_iter().map(String::into_bytes);
            Reply::Translated(Translated {
                fold,
                lines: lines.collect(),
            })
        }
        Query::Read {
            provider,
            ask,
            model,
            status,
            headers,
            body,
            now,
        } => Reply::Read(read(
            provider_of(&provider)?,
            &ask_of(ask),
            &model,
            (status, &headers, &body),
            now,
        )),
        Query::Budget { provider, headers } => {
            Reply::Budget(adapt::budget(provider_of(&provider)?, &headers))
        }
        Query::Known { provider, ask } => {
            let known = adapt::known(provider_of(&provider)?, &ask_of(ask));
            Reply::Known(known.map(|model| Read {
                status: 200,
                body: serde_json::to_vec(&model).unwrap_or_default(),
            }))
        }
    })
}

fn body(ctx: &QueryCtx, provider: &str, ask: Ask, parts: &[BlobId]) -> Result<Vec<u8>, Error> {
    let request = request(&joined(ctx, parts)?, false)?;
    adapt::body(provider_of(provider)?, &ask_of(ask), &request).map_err(refused)
}

fn joined(ctx: &QueryCtx, parts: &[BlobId]) -> Result<Vec<u8>, Error> {
    let mut joined = Vec::new();
    for part in parts {
        let blob = ctx
            .blob_get(*part)
            .ok_or_else(|| Error::new(code::NOT_FOUND, format!("no blob {part:?} holds a part")))?;
        joined.extend(blob.body);
    }
    Ok(joined)
}

fn request(bytes: &[u8], header: bool) -> Result<Request, Error> {
    let closed;
    let bytes = match header {
        true => {
            closed = [bytes, b"]}"].concat();
            &closed[..]
        }
        false => bytes,
    };
    serde_json::from_slice(bytes).map_err(|error| {
        Error::new(
            code::INVALID_INPUT,
            format!("the request is not the harness wire: {error}"),
        )
    })
}

fn refused(failure: Failure) -> Error {
    Error::new(code::INVALID_INPUT, failure.message)
}

fn provider_of(word: &str) -> Result<Provider, Error> {
    Provider::named(word).ok_or_else(|| {
        Error::new(
            code::INVALID_INPUT,
            format!("{word} is no provider model-adapter speaks"),
        )
    })
}

fn ask_of(ask: Ask) -> adapt::Ask {
    match ask {
        Ask::Turn => adapt::Ask::Turn,
        Ask::Summary => adapt::Ask::Summary,
        Ask::Model { name } => adapt::Ask::Model { name },
        Ask::Models => adapt::Ask::Models,
    }
}

fn folding(provider: Provider, model: &str, fold: &[u8]) -> Result<Folding, Error> {
    if fold.is_empty() {
        return Ok(Folding::new(provider, model));
    }
    serde_json::from_slice(fold).map_err(|error| {
        Error::new(
            code::INVALID_INPUT,
            format!("the fold does not read: {error}"),
        )
    })
}

fn read(
    provider: Provider,
    ask: &adapt::Ask,
    model: &str,
    (status, headers, body): (u16, &[(String, String)], &[u8]),
    now: u64,
) -> Read {
    let read = adapt::read(provider, ask, model, status, headers, body, now);
    Read {
        status: read.status,
        body: read.body,
    }
}

#[cfg(feature = "program")]
::program::export!(ModelAdapter);
