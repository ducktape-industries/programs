//! What a room hears of other programs' resources: each activity announced at an address it hears, or
//! below it, stands in its timeline as one line. The first listener at an address subscribes chat
//! there and the last lets it go, be it a room or the one newcomers are seated in, and chat takes
//! only what anyone may read, since everyone reads a room.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, not_found, wrong_state};
use messaging_trait::message::Status;
use messaging_trait::{Address, Notice, Post, Said};
use store::{Renamed, Set};
use subscriber_trait::{Announcement, under};
use subscriptions_trait::{Hears, seated};

use crate::discussed::resource;
use crate::state::channel;
use crate::{ChannelId, ChannelRow, HEARD, PageRequest, PageResponse, heard_id, rules};

type Path = String;

pub(crate) const HEARS: Set<(ChannelId, Path)> = Set::new("hears/");
pub(crate) const HEARD_IN: Set<(Path, ChannelId)> = Set::new("heard-in/");
/// The programs those addresses name, each kept under the id it had when a room first heard it.
pub(crate) const NAMES: Renamed = Renamed::new("heard-name/");

fn program_at(address: &str) -> Result<ProgramId, Error> {
    ducklink::program_of(address).ok_or_else(|| {
        invalid(format!(
            "`{address}` is no address: write a program and its path without the network, like @ducktape-industries/forge/programs/change/12"
        ))
    })
}

fn at_program(address: &str, program: &str) -> Path {
    under(address, program).unwrap_or_else(|| address.to_owned())
}

fn kept(ctx: &QueryCtx, address: &str) -> Result<Path, Error> {
    let program = ctx.runs_as(&program_at(address)?)?;
    Ok(at_program(address, &NAMES.stored(ctx, &program)?))
}

fn now(ctx: &QueryCtx, kept: &str) -> Result<Path, Error> {
    Ok(at_program(kept, &NAMES.now(ctx, &program_at(kept)?)?))
}

pub(crate) fn hear(ctx: &ExecCtx, id: &str, address: &str, on: bool) -> Result<(), Error> {
    let room = channel(ctx, id)?;
    let path = kept(ctx, address)?;
    crate::ops::touch_channel_for_policy(ctx, &room)?;
    let of_the_room = (room.id.clone(), path.clone());
    let of_the_address = (path.clone(), room.id.clone());
    match on {
        true => {
            may_hear(ctx, &room, address)?;
            listen(ctx, now(ctx, &path)?)?;
            HEARS.insert(ctx, &of_the_room);
            HEARD_IN.insert(ctx, &of_the_address);
        }
        false => {
            HEARS.remove(ctx, &of_the_room);
            HEARD_IN.remove(ctx, &of_the_address);
            leave(ctx, now(ctx, &path)?)?;
        }
    }
    Ok(())
}

fn may_hear(ctx: &QueryCtx, room: &ChannelRow, address: &str) -> Result<(), Error> {
    rules::not_dm(room)?;
    if room.archived {
        return Err(wrong_state(format!("#{} is archived", room.id)));
    }
    if is_sealed(ctx, room)? {
        return Err(wrong_state(format!(
            "#{} is sealed, so only its members' devices write what it shows: name a room that is not",
            room.id
        )));
    }
    let program = program_at(address)?;
    if ctx.code_of(&program)?.is_none() {
        return Err(not_found(format!(
            "no program runs here as `{program}`, so nothing is announced at `{address}`: one in a namespace is written with its @, like @ducktape-industries/forge"
        )));
    }
    let keeps_the_conversations = match messaging_trait::seated(ctx) {
        Some(keeper) => ctx.same_program(&program, &keeper)?,
        None => false,
    };
    if keeps_the_conversations {
        return Err(invalid(
            "a line in a room is itself said in a conversation, so a room that heard conversations would hear itself: conversations' Listen is how someone hears one",
        ));
    }
    Ok(())
}

fn is_sealed(ctx: &QueryCtx, room: &ChannelRow) -> Result<bool, Error> {
    let stands = messaging_trait::heads(ctx, vec![resource(&room.id)])?;
    Ok(stands.iter().any(|head| head.sealed == Some(true)))
}

/// Has the subscriptions role hand chat what is announced at an address.
pub(crate) fn listen(ctx: &ExecCtx, address: Path) -> Result<(), Error> {
    if seated(ctx).is_none() {
        let nothing = "no program fills the subscriptions role, so chat would hear of nothing";
        return Err(wrong_state(nothing));
    }
    subscriptions_trait::subscribe(ctx, address, Hears::WhatAnyoneMayRead).map(drop)
}

/// Lets an address go once nothing here listens at it any more.
pub(crate) fn leave(ctx: &ExecCtx, address: Path) -> Result<(), Error> {
    let rooms = HEARD_IN.prefix_of(&kept(ctx, &address)?).limit(1);
    let is_heard =
        !HEARD_IN.scan(ctx, rooms)?.is_empty() || crate::newcomers::listens_at(ctx, &address)?;
    if !is_heard {
        subscriptions_trait::unsubscribe(ctx, address);
    }
    Ok(())
}

/// Hands what happened elsewhere to each part of chat that waits for it.
pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    announced(ctx, activity)?;
    crate::networks::announced(ctx, activity)?;
    crate::newcomers::announced(ctx, activity)
}

fn rooms_hearing(ctx: &QueryCtx, activity: &Announcement) -> Result<BTreeSet<ChannelId>, Error> {
    let mut rooms = BTreeSet::new();
    for address in activity.addresses.iter().chain(&activity.related) {
        let above = subscriber_trait::lineage(&kept(ctx, address)?).unwrap_or_default();
        for path in above {
            let hearing = HEARD_IN.scan(ctx, HEARD_IN.prefix_of(&path))?;
            rooms.extend(hearing.into_iter().map(|(_, room)| room));
        }
    }
    Ok(rooms)
}

/// Shows an activity in every room that hears where it happened.
fn announced(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let rooms = rooms_hearing(ctx, activity)?;
    let Some((address, program)) = activity.addresses.first().zip(activity.program()) else {
        return Ok(());
    };
    if rooms.is_empty() {
        return Ok(());
    }
    let from = identity_role::account_of(ctx, &program)?;
    let tail = ducklink::parts(address).map(|(_, tail)| tail);
    let called = store::labels::asked(ctx, &program, tail.unwrap_or_default())?;
    let (subject, detail) = match called {
        Some(called) => (called, activity.text.clone()),
        None => (activity.text.clone(), String::new()),
    };
    let notice = Notice {
        kind: HEARD.into(),
        group: address.clone(),
        subject,
        link: Some(address.clone()),
        status: Status::Note,
        detail,
        concerns: Vec::new(),
    };
    let chat = crate::discussed::kept(ctx)?;
    for room in rooms {
        if channel(ctx, &room)?.archived {
            continue;
        }
        let line = Post {
            at: Address::of(resource(&room)),
            message_id: heard_id(&chat, from.unwrap_or_default(), activity.n, &room),
            said: Said::Notice {
                notice: notice.clone(),
                text: None,
                by: None,
            },
            author: None,
        };
        messaging_trait::try_post(ctx, line);
    }
    Ok(())
}

pub(crate) fn heard_by(
    ctx: &QueryCtx,
    id: &str,
    page: &PageRequest,
) -> Result<PageResponse<Path>, Error> {
    let heard = HEARS.range_of(ctx, &id.to_owned(), page)?;
    heard.try_map(|(_, path)| now(ctx, &path))
}

pub(crate) fn hearing(
    ctx: &QueryCtx,
    address: &str,
    page: &PageRequest,
) -> Result<PageResponse<ChannelId>, Error> {
    let rooms = HEARD_IN.range_of(ctx, &kept(ctx, address)?, page)?;
    Ok(rooms.map(|(_, room)| room))
}
