//! Users of other networks crosspond links, as a message names them: an account identity issued
//! a user over a link, its handle and profile, and a typed `@name@network` read as its mention.
use ::program::{Error, ProgramId, QueryCtx, unexpected_reply};
use crosspond_contract as role;
use identity_contract::{FOREIGN, Kind};

use crate::{AccountNumber, LinkId, NetworkId};

pub fn is_foreign(number: AccountNumber) -> bool {
    number & FOREIGN != 0
}

pub(crate) fn crosspond(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::CROSSPOND).ok().cloned()
}

fn ask(ctx: &QueryCtx, crosspond: &ProgramId, query: &role::Query) -> Result<role::Reply, Error> {
    ctx.query::<role::Query, role::Reply>(crosspond, query)
}

pub(crate) fn home(ctx: &QueryCtx, crosspond: &ProgramId) -> Result<NetworkId, Error> {
    match ask(ctx, crosspond, &role::Query::Home)? {
        role::Reply::Home(network) => Ok(network),
        other => Err(unexpected_reply(crosspond, "Home", &other)),
    }
}

fn link_of(
    ctx: &QueryCtx,
    crosspond: &ProgramId,
    link: LinkId,
) -> Result<Option<role::Link>, Error> {
    match ask(ctx, crosspond, &role::Query::Link { link })? {
        role::Reply::Link(row) => Ok(row),
        other => Err(unexpected_reply(crosspond, "Link", &other)),
    }
}

fn only<T: Copy>(held: &[T]) -> Option<T> {
    match held {
        [one] => Some(*one),
        _ => None,
    }
}

pub(crate) fn link_named(ctx: &QueryCtx, name: &str) -> Result<Option<LinkId>, Error> {
    let Some(crosspond) = crosspond(ctx) else {
        return Ok(None);
    };
    let asked = role::Query::Linked {
        name: name.into(),
        after: None,
        limit: Some(2),
    };
    match ask(ctx, &crosspond, &asked)? {
        role::Reply::Linked { links, .. } => Ok(only(&links)),
        other => Err(unexpected_reply(&crosspond, "Linked", &other)),
    }
}

pub(crate) fn account_named(
    ctx: &QueryCtx,
    link: LinkId,
    name: &str,
) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::ForeignNamed {
        link,
        name: name.into(),
        after: None,
        limit: 2,
    };
    match ctx.query::<identity::Query, identity::Reply>(&identity, &asked)? {
        identity::Reply::Numbers { numbers, .. } => Ok(only(&numbers)),
        other => Err(unexpected_reply(&identity, "ForeignNamed", &other)),
    }
}

pub fn foreign_profile(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber, String)>, Error> {
    if !is_foreign(number) {
        return Ok(None);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::Profile { number };
    match ctx.query::<identity::Query, identity::Reply>(&identity, &asked)? {
        identity::Reply::Profile(Some(profile)) => Ok(match profile.kind {
            Kind::Foreign { link, account } => Some((link, account, profile.name)),
            _ => None,
        }),
        identity::Reply::Profile(None) => Ok(None),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

pub fn foreign_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber)>, Error> {
    Ok(foreign_profile(ctx, number)?.map(|(link, account, _)| (link, account)))
}

pub fn foreign_handle(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<String>, Error> {
    let Some((link, _, name)) = foreign_profile(ctx, number)? else {
        return Ok(None);
    };
    let there = match crosspond(ctx) {
        Some(crosspond) => link_of(ctx, &crosspond, link)?.map(|row| row.name),
        None => None,
    };
    Ok(Some(match there {
        Some(there) => format!("{name}@{there}"),
        None => format!("{name}@link {link}"),
    }))
}

pub fn issued(
    ctx: &QueryCtx,
    link: LinkId,
    account: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::OfForeign { link, account })? {
        Reply::Number(number) => Ok(number),
        other => Err(unexpected_reply(&identity, "OfForeign", &other)),
    }
}
