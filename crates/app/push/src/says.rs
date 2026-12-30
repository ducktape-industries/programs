//! What the sender is told of the notices, as the program at the notifications role answers push by its
//! trait: which of them phones are woken for, what one says and who said it, and on which device an
//! account last saw some. The route's sending key alone reads it here.
use abi::open::Open;
use identity_role::Kind;
use notifications_trait::{NAME, Op, Query as Asked, Reply as Answered, ToCarry, ToldPage};
use program::within::ask;
use program::{
    AccountNumber, Error, Origin, QueryCtx, unauthorized, unexpected_reply, wrong_state,
};
use push_contract::{Received, SaidBy, Says};

use crate::ROUTED;

fn for_the_sender(ctx: &QueryCtx) -> Result<(), Error> {
    let route = ROUTED.get(ctx)?;
    let is_the_sender = match &ctx.env().origin {
        Origin::Root => true,
        Origin::Signed(key) => route.is_some_and(|route| key[..] == route.key),
        Origin::Program(_) => false,
    };
    match is_the_sender {
        true => Ok(()),
        false => Err(unauthorized(
            "what is told of the notices is read here by the route's sending key: an account reads its own at the notifications role",
        )),
    }
}

pub(crate) fn to_carry(ctx: &QueryCtx, after: u64, limit: u64) -> Result<ToCarry, Error> {
    for_the_sender(ctx)?;
    match ask::<Op>(ctx, &Asked::ToCarry { after, limit })? {
        Answered::ToCarry(told) => Ok(told),
        other => Err(unexpected_reply(NAME, "ToCarry", &other)),
    }
}

/// The first of an account's notices after one that is not quiet, where there is one, and how far its
/// devices showed them.
fn told(ctx: &QueryCtx, account: AccountNumber, after: u64) -> Result<ToldPage, Error> {
    let next = Asked::Told {
        account,
        after: Some(after),
        limit: Some(1),
    };
    match ask::<Op>(ctx, &next)? {
        Answered::Told(page) => Ok(page),
        other => Err(unexpected_reply(NAME, "Told", &other)),
    }
}

pub(crate) fn received(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Received>, Error> {
    for_the_sender(ctx)?;
    let page = told(ctx, account, u64::MAX)?;
    let on = page.received_on;
    Ok(page.received.map(|through| Received { through, on }))
}

fn said_by(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<SaidBy>, Error> {
    let known = identity_role::known(ctx, number)?;
    Ok(known.map(|known| SaidBy {
        name: known.called(),
        face: known.avatar,
        agent: matches!(known.kind(), Some(Kind::Program { .. })),
    }))
}

pub(crate) fn says(ctx: &QueryCtx, change: u64) -> Result<Option<Open<Says>>, Error> {
    for_the_sender(ctx)?;
    let Some(before) = change.checked_sub(1) else {
        return Ok(None);
    };
    let next = to_carry(ctx, before, 1)?.items.into_iter().next();
    let next = next.and_then(|next| next.read());
    let Some(carried) = next.filter(|next| next.number == change) else {
        return Ok(None);
    };
    let Some(told) = told(ctx, carried.account, before)?.items.into_iter().next() else {
        return Ok(None);
    };
    let told = told
        .read()
        .ok_or_else(|| wrong_state("the notice is told in a shape push does not read"))?;
    let Some(says) = Says::of(told) else {
        return Ok(None);
    };
    let said = says.said.as_ref().and_then(|(_, said)| said.read());
    let by = match said.and_then(|said| said.by) {
        Some(number) => said_by(ctx, number)?,
        None => None,
    };
    Ok(Some(Open::from(Says { by, ..says })))
}
