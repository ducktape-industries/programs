//! What huddle hears of a room a call is held in, and what it announces of a call: while one is held
//! in a room it hears who may post there, and judges again whoever the room let in; who is in a call,
//! and its end, it announces at the call's own address.
use ::program::within::filled_by;
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use messaging_trait::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, Place, seated};

use crate::Call;

const PROGRESS: &str = "progress";

/// The room a place's `channel` names, one of whichever program keeps the rooms: none where none does.
pub(crate) fn room(ctx: &QueryCtx, channel: &str) -> Option<Resource> {
    let keeper = filled_by::<rooms_trait::Op>(ctx)?;
    Some(rooms_trait::room(&keeper, channel))
}

pub(crate) fn is_a_room(ctx: &QueryCtx, resource: &Resource) -> Result<bool, Error> {
    let Some(keeper) = filled_by::<rooms_trait::Op>(ctx) else {
        return Ok(false);
    };
    let is_the_keepers = ctx.same_program(&resource.program, &keeper)?;
    Ok(is_the_keepers && resource.kind == rooms_trait::ROOM)
}

fn said_at(ctx: &QueryCtx, channel: &str) -> Option<Place> {
    let tail = messaging_trait::link::path(&Address::of(room(ctx, channel)?), None);
    Some(Place::at_role::<messaging_trait::Op>(tail))
}

pub(crate) fn hear(ctx: &ExecCtx, channel: &str) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    match said_at(ctx, channel) {
        Some(said_there) => subscriptions_trait::subscribe(ctx, said_there, Hears::All).map(drop),
        None => Ok(()),
    }
}

pub(crate) fn hear_no_more(ctx: &ExecCtx, channel: &str) {
    if let Some(said_there) = said_at(ctx, channel) {
        subscriptions_trait::unsubscribe(ctx, said_there);
    }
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
