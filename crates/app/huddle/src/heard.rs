//! What huddle hears of a room a call is held in, and what it announces of a call: while one is held
//! in a room it hears who may post there, and judges again whoever the room let in; who is in a call,
//! and its end, it announces at the call's own address.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use messaging_trait::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, Place, seated};

use crate::Call;

const PROGRESS: &str = "progress";

/// The room as the network names it now, for whoever a place's `channel` names it to.
pub(crate) fn room(ctx: &QueryCtx, channel: &str) -> Result<Resource, Error> {
    let chat = ctx.runs_as(chat_contract::PROGRAM)?;
    Ok(Resource::new(&chat, chat_contract::ROOM, channel))
}

fn said_at(ctx: &QueryCtx, channel: &str) -> Result<Place, Error> {
    let tail = messaging_trait::link::path(&Address::of(room(ctx, channel)?), None);
    Ok(Place::at_role::<messaging_trait::Op>(tail))
}

pub(crate) fn hear(ctx: &ExecCtx, channel: &str) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    subscriptions_trait::subscribe(ctx, said_at(ctx, channel)?, Hears::All).map(drop)
}

pub(crate) fn hear_no_more(ctx: &ExecCtx, channel: &str) -> Result<(), Error> {
    subscriptions_trait::unsubscribe(ctx, said_at(ctx, channel)?);
    Ok(())
}

pub(crate) fn announce_progress(ctx: &ExecCtx, id: &str, call: &Call) {
    let Some(address) = ducklink::path(&ctx.env().program, &["call", id]) else {
        return;
    };
    let text = match call.over() {
        true => "the call ended".to_owned(),
        false => format!("{} in the call", call.joined.len()),
    };
    let moved = Announced {
        addresses: vec![address],
        kind: PROGRESS.to_owned(),
        by: None,
        text,
        settles: false,
        asks: false,
        closed: call.over(),
        related: Vec::new(),
        event: Vec::new(),
    };
    subscriptions_trait::announce(ctx, moved, None);
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement, now: u64) -> Result<(), Error> {
    let program = activity.program().unwrap_or_default();
    let by_messaging = match messaging_trait::seated(ctx) {
        Some(messaging) => ctx.same_program(&program, &messaging)?,
        None => false,
    };
    let tells_of_access = by_messaging && activity.kind == ACCESS_KIND;
    if !tells_of_access {
        return Ok(());
    }
    let changed: AccessChanged = abi::decode(&activity.event)
        .map_err(|_| invalid("an access activity carries messaging's borsh AccessChanged"))?;
    crate::rules::access_changed(ctx, changed, now)
}
