//! What the sender is told of the notices: push asks the program at the notifications role for it and
//! passes the answer on, so the sender knows no row of that program's.
use abi::role::halo::MAX_PAGE;
use notifications_trait::{Carried, ToCarry};
use program::{Ctx, Error, code, wrong_state};
use push_contract::Received;

use super::hosted::query;
use crate::{Push, Query, Reply};

/// How far the notices go, as the sender follows it.
pub(super) const NOTICES: u32 = 0;

/// Has each notice wake the sender from now on, whichever program tells them. A computer the route does not
/// name is refused, and hears of it as the route comes to name it.
pub(super) async fn follow(ctx: &Ctx) -> Result<(), Error> {
    let push = ctx.env().program.clone();
    let how_far = Query::ToCarry { after: 0, limit: 0 };
    match followed_trait::follow_of::<Push>(ctx, NOTICES, &push, &how_far).await {
        Ok(_) => Ok(()),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(()),
        Err(failed) => Err(failed),
    }
}

async fn told(ctx: &Ctx, after: u64, limit: u64) -> Result<ToCarry, Error> {
    match query(ctx, Query::ToCarry { after, limit }).await? {
        Reply::ToCarry(told) => Ok(told),
        _ => Err(wrong_state("push answered ToCarry with another reply")),
    }
}

pub(super) async fn newest(ctx: &Ctx) -> Result<u64, Error> {
    Ok(told(ctx, 0, 0).await?.newest)
}

/// What phones are woken for of the notices after one, a page of them.
pub(super) async fn after(ctx: &Ctx, after: u64) -> Result<ToCarry, Error> {
    let told = told(ctx, after, MAX_PAGE.into()).await?;
    let goes_on = told.through > after;
    let is_at_the_end = after >= told.newest;
    match goes_on || is_at_the_end {
        true => Ok(told),
        false => Err(wrong_state("the notices end before the newest of them")),
    }
}

/// Notice `number`, where phones are woken for it.
pub(super) async fn one(ctx: &Ctx, number: u64) -> Result<Option<Carried>, Error> {
    let Some(before) = number.checked_sub(1) else {
        return Ok(None);
    };
    let next = told(ctx, before, 1).await?.items.into_iter().next();
    let next = next.and_then(|next| next.read());
    Ok(next.filter(|next| next.number == number))
}

pub(super) async fn received(ctx: &Ctx, account: u64) -> Result<Option<Received>, Error> {
    match query(ctx, Query::Received { account }).await? {
        Reply::Received(received) => Ok(received),
        _ => Err(wrong_state("push answered Received with another reply")),
    }
}
