//! Users of other networks crosspond links, as a message names them: an account identity issued
//! a user over a link, its handle and profile, and a typed `@name@network` read as its mention.
use ::program::{Error, QueryCtx, unexpected_reply};
pub use conversations_contract::foreign::*;

use crate::{AccountNumber, LinkId};
use crosspond_contract as role;

fn only<T: Copy>(held: &[T]) -> Option<T> {
    match held {
        [one] => Some(*one),
        _ => None,
    }
}

pub(crate) fn link_called(ctx: &QueryCtx, called: &str) -> Result<Option<LinkId>, Error> {
    let Some(crosspond) = crosspond(ctx) else {
        return Ok(None);
    };
    let asked = role::Query::LinkedAs {
        called: called.into(),
        after: None,
        limit: Some(2),
    };
    match ask(ctx, &crosspond, &asked)? {
        role::Reply::Linked { links, .. } => Ok(only(&links)),
        other => Err(unexpected_reply(&crosspond, "LinkedAs", &other)),
    }
}

pub(crate) fn account_named(
    ctx: &QueryCtx,
    link: LinkId,
    name: &str,
) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ForeignNamed {
        link,
        name: name.into(),
        after: None,
        limit: 2,
    };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Numbers { numbers, .. } => Ok(only(&numbers)),
        other => Err(unexpected_reply(&identity, "ForeignNamed", &other)),
    }
}
