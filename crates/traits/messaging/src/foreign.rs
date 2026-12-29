//! Accounts of linked networks as this one numbers them: whether one is, whose it is there, and
//! what it is called here.
use ::program::{AccountNumber, Error, QueryCtx, unexpected_reply};
use crosspond_trait::LinkId;
use identity_contract::{Being, FOREIGN, Kind};

pub fn is_foreign(number: AccountNumber) -> bool {
    number & FOREIGN != 0
}

/// The name of the network at the other end of a link, none where nothing here keeps that link.
pub fn network_named(ctx: &QueryCtx, link: LinkId) -> Result<Option<String>, Error> {
    if crosspond_trait::seated(ctx).is_none() {
        return Ok(None);
    }
    Ok(crosspond_trait::link(ctx, link)?.map(|row| row.name))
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

pub fn foreign_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber)>, Error> {
    if !is_foreign(number) {
        return Ok(None);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Profile { number };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(&identity, &asked)? {
        identity_contract::Reply::Profile(Some(profile)) => Ok(match profile.kind {
            Kind::Foreign { link, account } => Some((link, account)),
            _ => None,
        }),
        identity_contract::Reply::Profile(None) => Ok(None),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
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
