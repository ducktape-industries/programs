//! Users of other networks crosspond links, as a message names them: an account identity issued
//! a user over a link, its handle and profile, and a typed `@name@network` read as its mention.
use ::program::{Error, QueryCtx};
pub use conversations_contract::foreign::*;
use identity_role::ask;
use store::PageRequest;

use crate::{AccountNumber, LinkId};
use crosspond_trait::Which;

fn only<T: Copy>(held: &[T]) -> Option<T> {
    match held {
        [one] => Some(*one),
        _ => None,
    }
}

pub(crate) fn link_called(ctx: &QueryCtx, called: &str) -> Result<Option<LinkId>, Error> {
    if crosspond_trait::seated(ctx).is_none() {
        return Ok(None);
    }
    let called = Which::Called(called.into());
    let held = crosspond_trait::links(ctx, called, None, Some(2))?;
    Ok(only(&held.links))
}

pub(crate) fn account_named(
    ctx: &QueryCtx,
    link: LinkId,
    name: &str,
) -> Result<Option<AccountNumber>, Error> {
    let which = identity_role::Which::Linked {
        link,
        name: Some(name.into()),
    };
    let page = PageRequest::first(2);
    let found = ctx.ask_role(ask::Find { which, page })?.accounts.items;
    let numbers: Vec<_> = found
        .into_iter()
        .filter_map(|known| Some(known.read()?.number))
        .collect();
    Ok(only(&numbers))
}
