//! Accounts of linked networks as this one numbers them: whether one is, whose it is there, and
//! what it is called here.
use ::program::{AccountNumber, Error, QueryCtx};
use crosspond_trait::LinkId;
use identity_role::{FOREIGN, Kind, Nature, ask, known};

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
    let nature = known(ctx, number)?.and_then(|known| known.nature());
    Ok(match nature {
        Some(nature) => nature == Nature::Person,
        None => is_foreign(number),
    })
}

pub fn foreign_of(
    ctx: &QueryCtx,
    number: AccountNumber,
) -> Result<Option<(LinkId, AccountNumber)>, Error> {
    if !is_foreign(number) {
        return Ok(None);
    }
    let kind = known(ctx, number)?.and_then(|known| known.kind());
    Ok(match kind {
        Some(Kind::Foreign { link, account }) => Some((link, account)),
        Some(Kind::User | Kind::Program { .. } | Kind::System(_)) | None => None,
    })
}

pub fn issued(
    ctx: &QueryCtx,
    link: LinkId,
    account: AccountNumber,
) -> Result<Option<AccountNumber>, Error> {
    ctx.ask_role(ask::OfForeign { link, account })
}
