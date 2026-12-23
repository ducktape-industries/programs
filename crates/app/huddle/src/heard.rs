//! What huddle hears of a room a call is held in: from the first call there until the last one
//! ends it subscribes to the room's conversation, and when that announces that who may post there
//! may have changed, whoever is in its calls because the room let them is judged again.
use ::program::{Error, ExecCtx, QueryCtx, Reply, invalid, unauthorized};
use conversations_contract::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriptions_contract::{Announcement, Op as Subscription};

use crate::announced_as;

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
