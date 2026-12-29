//! What a list says of chat's rooms: the room a link leads into, and the rooms a reader has, the
//! shared ones they sit in and then their direct ones, the one last spoken in first. When a room was
//! last spoken in is conversations' to say, and is asked of it each time.
use std::collections::BTreeMap;

use ::program::{Error, Principal, QueryCtx, unexpected_reply};
use store::things::Thing;
use store::{Budget, KeyCodec, PageRequest, PageResponse};

use crate::previews::room_title;
use crate::reader::Reader;
use crate::state::{CHANNELS, ChannelId, MEMBERS};

const SHARED_ROOMS: u8 = 0;
const DIRECT_ROOMS: u8 = 1;
/// What it takes to read a shared room of the list and whether someone sits there, or above it.
const FUEL_OF_A_ROOM: u64 = 100_000;

pub(crate) fn thing(
    ctx: &QueryCtx,
    reader: &Reader,
    path: &[String],
) -> Result<Option<Thing>, Error> {
    let Some(room) = path.first() else {
        return Ok(Some(Thing::default()));
    };
    let Some(channel) = CHANNELS.get(ctx, room)? else {
        return Ok(None);
    };
    let Some(title) = room_title(ctx, reader, room)? else {
        return Ok(Some(Thing::named(vec![room.clone()], "").leaves_lists()));
    };
    let thing = Thing::named(vec![room.clone()], title);
    Ok(Some(match channel.archived {
        true => thing.leaves_lists(),
        false => thing.found(),
    }))
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    reader: &Reader,
    page: &PageRequest,
) -> Result<PageResponse<Thing>, Error> {
    let who = reader.account(ctx)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&(store::things::LISTED, &who)))?;
    let Some(who) = who else {
        return Ok(listing.page(Vec::new(), None));
    };
    let rooms = listing.each(
        [(SHARED_ROOMS, ()), (DIRECT_ROOMS, ())],
        |part, (), page| match *part {
            SHARED_ROOMS => shared(ctx, &who, page),
            _ => last_spoken_in_first(ctx, &who, page),
        },
    )?;
    let mut things = Vec::new();
    for room in rooms.items {
        let title = room_title(ctx, reader, &room)?;
        things.extend(title.map(|title| Thing::named(vec![room], title).found()));
    }
    Ok(PageResponse {
        height: rooms.height,
        items: things,
        next: rooms.next,
    })
}

fn shared(
    ctx: &QueryCtx,
    who: &Principal,
    page: &PageRequest,
) -> Result<PageResponse<ChannelId>, Error> {
    let sits_there = |room: &ChannelId| MEMBERS.has(ctx, &(room.clone(), who.clone()));
    let mut budget = Budget::of_a_page();
    let mut page = page.clone();
    let mut left = page.limit();
    let mut sat_in = Vec::new();
    loop {
        let rooms = crate::shown::shared(ctx, &page)?;
        budget.spend(FUEL_OF_A_ROOM * rooms.items.len() as u64);
        let seated: Vec<ChannelId> = rooms.items.into_iter().filter(sits_there).collect();
        left -= seated.len() as u64;
        sat_in.extend(seated);
        let goes_on = rooms.next.is_some() & (left > 0) & !budget.is_spent();
        if !goes_on {
            return Ok(PageResponse {
                height: rooms.height,
                items: sat_in,
                next: rooms.next,
            });
        }
        page = PageRequest::resume(rooms.next, left);
    }
}

fn last_spoken_in_first(
    ctx: &QueryCtx,
    who: &Principal,
    page: &PageRequest,
) -> Result<PageResponse<ChannelId>, Error> {
    let rooms = crate::shown::directs(ctx, who, &PageRequest::every())?.items;
    let spoken = spoken_at(ctx, &rooms)?;
    let mut directs = Vec::new();
    for room in rooms {
        let at = match spoken.get(&room) {
            Some(at) => *at,
            None => (CHANNELS.get(ctx, &room)?).map_or(0, |channel| channel.created_at),
        };
        directs.push(((at, room.clone()).key_bytes(), room));
    }
    directs.sort();
    let newest_first = directs.into_iter().rev();
    let listing = page.listing(ctx, PageRequest::scope_of(&("directs-listed", who)))?;
    Ok(listing.reply_descending(newest_first))
}

fn spoken_at(ctx: &QueryCtx, rooms: &[ChannelId]) -> Result<BTreeMap<ChannelId, u64>, Error> {
    use conversations_contract::{PROGRAM, Query, Reply};
    if rooms.is_empty() {
        return Ok(BTreeMap::new());
    }
    let resources = rooms.iter().map(|room| crate::discussed::resource(room));
    let asked = Query::SpokenAt {
        resources: resources.collect(),
    };
    match ctx.query::<Query, Reply>(PROGRAM, &asked)? {
        Reply::SpokenAt(spoken) => {
            let spoken = spoken.into_iter();
            Ok(spoken.map(|(resource, at)| (resource.id, at)).collect())
        }
        other => Err(unexpected_reply(PROGRAM, "SpokenAt", &other)),
    }
}
