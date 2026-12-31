//! What huddle hears of a thing a call is held at, and what it announces of a call: while one is held
//! there it hears who may post there, and judges again whoever that let in; who is in a call,
//! and its end, it announces at the call's own address.
use ::program::{Error, ExecCtx, invalid};
use messaging_trait::{ACCESS_KIND, AccessChanged, Address, Resource};
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, Place, seated};

use crate::Call;

const PROGRESS: &str = "progress";

fn said_at(resource: &Resource) -> Place {
    let tail = messaging_trait::link::path(&Address::of(resource.clone()), None);
    Place::at_role::<messaging_trait::Op>(tail)
}

pub(crate) fn hear(ctx: &ExecCtx, resource: &Resource) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    subscriptions_trait::subscribe(ctx, said_at(resource), Hears::All).map(drop)
}

pub(crate) fn hear_no_more(ctx: &ExecCtx, resource: &Resource) {
    subscriptions_trait::unsubscribe(ctx, said_at(resource));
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
