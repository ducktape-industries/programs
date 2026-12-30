//! A promise's conversation: everyone reads it and posts there, it keeps no threads, and whoever
//! proposed the promise hears what is said.
use ::program::{Error, QueryCtx};
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, Resource, What,
};

use crate::state::PROMISES;
use crate::{PROMISE, Promise};

fn discussed(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Promise>, Error> {
    let id = id.parse().ok().filter(|_| kind == PROMISE);
    match id {
        Some(id) => PROMISES.get(ctx, &id),
        None => Ok(None),
    }
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let promise = discussed(ctx, kind, id)?;
    Ok(promise.map(|promise| Access {
        readers: Readers::Anyone,
        posting: Posting::Anyone,
        hearing: Some(Hearing {
            owner: Some(promise.proposed.by),
            level: Level::All,
        }),
        apart: false,
        threads: false,
        tells_around: false,
        rules: None,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    let promise = discussed(ctx, kind, id)?;
    Ok(promise.map(|promise| Label {
        title: promise.terms.words,
        path: vec![promise.id.to_string()],
    }))
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let (kind, id) = match what {
        What::Object { kind, id, part } if part.is_empty() => (kind, id),
        What::Object { .. } | What::Item { .. } => return Ok(None),
        What::Link { tail } => match tail.as_slice() {
            [id] => (PROMISE.to_owned(), id.clone()),
            _ => return Ok(None),
        },
    };
    let label = label(ctx, &kind, &id)?;
    Ok(label.map(|label| Described {
        at: Address::of(Resource::new(ctx.env().program.as_str(), &kind, &id)),
        seq: None,
        label: Some(label),
    }))
}
