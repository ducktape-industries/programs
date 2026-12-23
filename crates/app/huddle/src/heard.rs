//! What huddle hears of a room a call is held in, and what it announces of a call: while one is held
//! in a room it hears who may post there, and judges again whoever the room let in; who is in a call,
//! and its end, it announces at the call's own address.
use ::program::{Error, ExecCtx, QueryCtx, Reply, invalid, unauthorized};
use conversations_contract::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriptions_contract::{Announced, Announcement, Op as Subscription};

use crate::{Call, announced_as};

const PROGRESS: &str = "progress";

fn room(ctx: &QueryCtx, channel: &str) -> Result<Option<String>, Error> {
    let chat = subscriptions_contract::current_name(ctx, chat_contract::PROGRAM)?;
    let room = Address::of(Resource::new(&chat, chat_contract::ROOM, channel));
    let tail = conversations_contract::link::path(&room, None);
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    Ok(ducklink::path(conversations_contract::PROGRAM, &tail))
}

pub(crate) fn hear(ctx: &ExecCtx, channel: &str) -> Result<(), Error> {
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let Some(address) = room(ctx, channel)? else {
        return Ok(());
    };
    let subscribe = Subscription::Subscribe {
        address,
        deliver: announced_as(),
    };
    ctx.emit(seat, &subscribe, Reply::None);
    Ok(())
}

pub(crate) fn hear_no_more(ctx: &ExecCtx, channel: &str) -> Result<(), Error> {
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let Some(address) = room(ctx, channel)? else {
        return Ok(());
    };
    ctx.emit(seat, &Subscription::Unsubscribe { address }, Reply::Wanted);
    Ok(())
}

pub(crate) fn announce_progress(ctx: &ExecCtx, id: &str, call: &Call) {
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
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
    ctx.emit(seat, &Subscription::Announce(moved), Reply::Wanted);
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement, now: u64) -> Result<(), Error> {
    let from_the_role = match subscriptions_contract::seated(ctx.env()) {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the subscriptions role hands huddle an activity",
        ));
    }
    let program = activity.program().unwrap_or_default();
    let of_conversations = ctx.same_program(&program, conversations_contract::PROGRAM)?;
    let tells_of_access = of_conversations && activity.kind == ACCESS_KIND;
    if !tells_of_access {
        return Ok(());
    }
    let changed: AccessChanged = abi::decode(&activity.event)
        .map_err(|_| invalid("an access activity carries conversations' borsh AccessChanged"))?;
    crate::rules::access_changed(ctx, changed, now)
}
