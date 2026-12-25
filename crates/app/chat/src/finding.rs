//! Rooms found by the words of their name or by how their id starts. A room is kept through
//! `opened::keep` alone, which rewrites what it is found by; until the rooms from before are noted,
//! a search reads every room.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_contract::name;
use store::{Indexed, PageRequest, PageResponse, Set};

use crate::state::{CHANNELS, ChannelId, JoinWalk, OPENED, OPENED_NOTED};
use crate::{ChannelRow, RoomName, is_direct};

pub(crate) const BY_NAME: Set<Word> = Set::new("by-name/");
pub(crate) const NOTED: Indexed = Indexed::new("by-name-noted");

/// A room's name from one of its words on, and the room.
type Word = (String, ChannelId);

fn words(channel: &ChannelRow) -> Vec<Word> {
    let found = !channel.archived & !is_direct(&channel.id);
    if !found {
        return Vec::new();
    }
    let name = name::key(&channel.name);
    name::words(&name)
        .map(|rest| (rest.to_owned(), channel.id.clone()))
        .collect()
}

pub(crate) fn rewrite(ctx: &ExecCtx, was: Option<&ChannelRow>, now: &ChannelRow) {
    let held = was.map(words).unwrap_or_default();
    let words = words(now);
    for gone in held.iter().filter(|word| !words.contains(word)) {
        BY_NAME.remove(ctx, gone);
    }
    for word in &words {
        BY_NAME.insert(ctx, word);
    }
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &CHANNELS, limit, |_, channel| {
        rewrite(ctx, None, &channel);
        Ok(())
    })
}

pub(crate) fn named(
    ctx: &QueryCtx,
    starts: &str,
    page: &PageRequest,
) -> Result<PageResponse<RoomName>, Error> {
    let starts = name::key(starts);
    let prefix = BY_NAME.starting(&starts);
    let listing = page.listing(ctx, prefix.clone())?;
    let found = match NOTED.whole(ctx)? {
        true => BY_NAME.scan(ctx, listing.scan_ahead(&prefix))?,
        false => {
            let every = CHANNELS.all(ctx)?.into_iter();
            let every = every.flat_map(|(_, channel)| words(&channel));
            let mut found: Vec<Word> = every
                .filter(|(rest, _)| rest.starts_with(&starts))
                .collect();
            found.sort();
            found
        }
    };
    let found = listing.reply(found.into_iter().map(|word| (BY_NAME.key(&word), word)));
    let mut rooms = Vec::new();
    for (rest, id) in found.items {
        let Some(channel) = CHANNELS.get(ctx, &id)? else {
            continue;
        };
        let name = name::key(&channel.name);
        let first = name::words(&name).find(|rest| rest.starts_with(&starts));
        if first == Some(rest.as_str()) {
            let name = channel.name;
            rooms.push(RoomName { id, name });
        }
    }
    Ok(PageResponse {
        height: found.height,
        items: rooms,
        next: found.next,
    })
}

pub(crate) fn under(
    ctx: &QueryCtx,
    starts: &str,
    page: &PageRequest,
) -> Result<PageResponse<RoomName>, Error> {
    let prefix = OPENED.starting(starts);
    let listing = page.listing(ctx, prefix.clone())?;
    let ids = match OPENED_NOTED.get(ctx)? == Some(JoinWalk::Done) {
        true => OPENED.scan(ctx, listing.scan_ahead(&prefix))?,
        false => {
            let every = CHANNELS.all(ctx)?.into_iter();
            let open = every.filter(|(id, channel)| !channel.archived & id.starts_with(starts));
            open.map(|(id, _)| id).collect()
        }
    };
    as_named(
        ctx,
        listing.reply(ids.into_iter().map(|id| (OPENED.key(&id), id))),
    )
}

pub(crate) fn as_named(
    ctx: &QueryCtx,
    ids: PageResponse<ChannelId>,
) -> Result<PageResponse<RoomName>, Error> {
    let named = ids.items.into_iter().map(|id| {
        let channel = CHANNELS.get(ctx, &id)?;
        Ok(channel.map(|channel| RoomName {
            id,
            name: channel.name,
        }))
    });
    Ok(PageResponse {
        height: ids.height,
        items: named
            .collect::<Result<Vec<_>, Error>>()?
            .into_iter()
            .flatten()
            .collect(),
        next: ids.next,
    })
}
