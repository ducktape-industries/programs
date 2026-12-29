//! Rooms found by the words of their name or by how their id starts, each noted by `opened::keep`
//! alone; a search reads every room until those from before are. links_found adds the direct rooms a
//! reader has, by whom each is with, whom identity finds, and last the archived rooms, which are put
//! away and stand in no list, so that whoever wants one back gets to it.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::name;
use store::found::{FoundBy, FoundLink};
use store::{Indexed, PageRequest, PageResponse, PageRows, Set};

use crate::reader::Reader;
use crate::state::{CHANNELS, ChannelId, JoinWalk, OPENED, OPENED_NOTED};
use crate::{ChannelRow, RoomName, direct_room, is_direct};

const ROOMS: u8 = 0;
const DIRECT_ROOMS: u8 = 1;
const ARCHIVED_ROOMS: u8 = 2;

pub(crate) const BY_NAME: Set<Word> = Set::new("by-name/");
pub(crate) const NOTED: Indexed = Indexed::new("by-name-whole");
/// The same of the archived rooms, which a network can hold a hundred times as many of.
pub(crate) const ARCHIVED_BY_NAME: Set<Word> = Set::new("archived-by-name/");
pub(crate) const ARCHIVED_NOTED: Indexed = Indexed::new("archived-by-name-whole");

/// A room's name from one of its words on, and the room.
type Word = (String, ChannelId);

fn by_name(archived: bool) -> (Set<Word>, Indexed) {
    match archived {
        true => (ARCHIVED_BY_NAME, ARCHIVED_NOTED),
        false => (BY_NAME, NOTED),
    }
}

/// The words a room is found by among the archived rooms, or among the others.
fn words(channel: &ChannelRow, archived: bool) -> Vec<Word> {
    let found = (channel.archived == archived) & !is_direct(&channel.id);
    if !found {
        return Vec::new();
    }
    let name = name::key(&channel.name);
    name::words(&name)
        .map(|rest| (rest.to_owned(), channel.id.clone()))
        .collect()
}

pub(crate) fn rewrite(ctx: &ExecCtx, was: Option<&ChannelRow>, now: &ChannelRow) {
    for archived in [false, true] {
        let (by_name, _) = by_name(archived);
        let held = was.map(|was| words(was, archived)).unwrap_or_default();
        let words = words(now, archived);
        for gone in held.iter().filter(|word| !words.contains(word)) {
            by_name.remove(ctx, gone);
        }
        for word in &words {
            by_name.insert(ctx, word);
        }
    }
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &CHANNELS, limit, |_, channel| {
        for word in words(&channel, false) {
            BY_NAME.insert(ctx, &word);
        }
        Ok(())
    })
}

/// Notes archived rooms up to the one that brings the rows written to `most`: a name is a row a word,
/// and in a script written without spaces a row a letter. A room that writes none counts as one.
pub(crate) fn note_archived_page(ctx: &ExecCtx, most: usize) -> Result<bool, Error> {
    let mut written = 0;
    while written < most {
        let is_whole = ARCHIVED_NOTED.page(ctx, &CHANNELS, 1, |_, channel| {
            let words = words(&channel, true);
            for word in &words {
                ARCHIVED_BY_NAME.insert(ctx, word);
            }
            written += words.len().max(1);
            Ok(())
        })?;
        if is_whole {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn named(
    ctx: &QueryCtx,
    archived: bool,
    starts: &str,
    page: &PageRequest,
) -> Result<PageResponse<RoomName>, Error> {
    let starts = name::key(starts);
    let (by_name, noted) = by_name(archived);
    let prefix = by_name.starting(&starts);
    let listing = page.listing(ctx, prefix.clone())?;
    let found = match noted.whole(ctx)? {
        true => by_name.scan(ctx, listing.scan_ahead(&prefix))?,
        false => {
            let every = CHANNELS.all(ctx)?.into_iter();
            let every = every.flat_map(|(_, channel)| words(&channel, archived));
            let mut found: Vec<Word> = every
                .filter(|(rest, _)| rest.starts_with(&starts))
                .collect();
            found.sort();
            found
        }
    };
    let found = listing.reply(found.into_iter().map(|word| (by_name.key(&word), word)));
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

pub(crate) fn links(
    ctx: &QueryCtx,
    reader: &Reader,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let account = reader.account(ctx)?.and_then(|reader| reader.account());
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", account, typed)))?;
    let parts = [
        (ROOMS, ("", FoundBy::Name)),
        (DIRECT_ROOMS, ("Direct message", FoundBy::Name)),
        (ARCHIVED_ROOMS, ("Archived", FoundBy::NamePutAway)),
    ];
    let found = listing.each(parts, |part, called, page| {
        let rooms = match (*part, account) {
            (ROOMS, _) => PageRows::from(named(ctx, false, typed, page)?),
            (ARCHIVED_ROOMS, _) => PageRows::from(named(ctx, true, typed, page)?),
            (_, Some(account)) => with_those_named(ctx, account, typed, page)?,
            (_, None) => PageRows {
                items: Vec::new(),
                next: None,
            },
        };
        let items = rooms.items.into_iter().map(|room| (room, called));
        Ok(PageRows {
            items: items.collect(),
            next: rooms.next,
        })
    })?;
    let program = &ctx.env().program;
    Ok(found.filter_map(|(room, (beside, by))| {
        Some(FoundLink {
            address: ducklink::path(program, &[&room.id])?,
            beside: beside.to_owned(),
            name: room.name,
            by,
        })
    }))
}

fn with_those_named(
    ctx: &QueryCtx,
    account: AccountNumber,
    typed: &str,
    page: &PageRequest,
) -> Result<PageRows<RoomName>, Error> {
    let identity = &ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Named {
        starts: typed.to_owned(),
        programs: false,
        page: page.clone(),
    };
    let found = match ctx.query(identity, &asked)? {
        identity_contract::Reply::Found(found) => found,
        other => return Err(unexpected_reply(identity, "Named", &other)),
    };
    let mut rooms = Vec::new();
    for face in found.items.iter().filter_map(|face| face.read()) {
        let id = direct_room(account, &face);
        if CHANNELS.has(ctx, &id) {
            let name = face.called();
            rooms.push(RoomName { id, name });
        }
    }
    Ok(PageRows {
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
