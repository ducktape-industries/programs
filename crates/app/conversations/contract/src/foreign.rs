use crate::{AccountNumber, LinkId, NetworkId};
use ::program::{Error, ProgramId, QueryCtx, unexpected_reply};
use crosspond_contract as role;
use identity_contract::{Being, FOREIGN, Kind};

pub fn is_foreign(number: AccountNumber) -> bool {
    number & FOREIGN != 0
}

pub fn crosspond(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::CROSSPOND).ok().cloned()
}

pub fn ask(
    ctx: &QueryCtx,
    crosspond: &ProgramId,
    query: &role::Query,
) -> Result<role::Reply, Error> {
    ctx.query::<role::Query, role::Reply>(crosspond, query)
}

pub fn home(ctx: &QueryCtx, crosspond: &ProgramId) -> Result<NetworkId, Error> {
    match ask(ctx, crosspond, &role::Query::Home)? {
        role::Reply::Home(network) => Ok(network),
        other => Err(unexpected_reply(crosspond, "Home", &other)),
    }
}

pub fn link_of(
    ctx: &QueryCtx,
    crosspond: &ProgramId,
    link: LinkId,
) -> Result<Option<role::Link>, Error> {
    match ask(ctx, crosspond, &role::Query::Link { link })? {
        role::Reply::Link(row) => Ok(row),
        other => Err(unexpected_reply(crosspond, "Link", &other)),
    }
}

pub fn is_a_person(ctx: &QueryCtx, number: AccountNumber) -> Result<bool, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Being { number })? {
        Reply::Being(Some(being)) => Ok(being == Being::Person),
        Reply::Being(None) => Ok(is_foreign(number)),
        other => Err(unexpected_reply(&identity, "Being", &other)),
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
    let asked = identity_contract::Query::Profile { number };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Profile(Some(profile)) => Ok(match profile.kind {
            Kind::Foreign { link, account } => Some((link, account, profile.name)),
            _ => None,
        }),
        identity_contract::Reply::Profile(None) => Ok(None),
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
        Some(there) => format!("{there}/{name}"),
        None => format!("link {link}/{name}"),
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
