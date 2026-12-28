//! Rooms found by the words of their name or by how their id starts, each noted by `opened::keep`
//! alone; a search reads every room until those from before are. links_found adds the direct rooms a
//! reader has, by whom each is with, whom identity finds.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::{Face, Kind, name};
use store::found::{FoundBy, FoundLink};
use store::{Indexed, PageRequest, PageResponse, PageRows, Set};

use crate::reader::Reader;
use crate::state::{CHANNELS, ChannelId, JoinWalk, OPENED, OPENED_NOTED};
use crate::{ChannelRow, RoomName, direct_channel_id, is_direct};

const ROOMS: u8 = 0;
const DIRECT_ROOMS: u8 = 1;

pub(crate) const BY_NAME: Set<Word> = Set::new("by-name/");
pub(crate) const NOTED: Indexed = Indexed::new("by-name-whole");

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

pub(crate) fn links(
    ctx: &QueryCtx,
    reader: &Reader,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let account = reader.account(ctx)?.and_then(|reader| reader.account());
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", account, typed)))?;
    let found = listing.each([(ROOMS, ()), (DIRECT_ROOMS, ())], |part, (), page| {
        match (*part, account) {
            (ROOMS, _) => Ok(PageRows::from(named(ctx, typed, page)?)),
            (_, Some(account)) => with_those_named(ctx, account, typed, page),
            (_, None) => Ok(PageRows {
                items: Vec::new(),
                next: None,
            }),
        }
    })?;
    let program = &ctx.env().program;
    Ok(found.filter_map(|room| {
        Some(FoundLink {
            address: ducklink::path(program, &[&room.id])?,
            beside: match is_direct(&room.id) {
                true => "Direct message".to_owned(),
                false => String::new(),
            },
            name: room.name,
            by: FoundBy::Name,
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
            let name = conversations_contract::name_of(ctx, face.number)?;
            rooms.push(RoomName { id, name });
        }
    }
    Ok(PageRows {
        items: rooms,
        next: found.next,
    })
}

fn direct_room(account: AccountNumber, peer: &Face) -> ChannelId {
    let afar = match peer.kind {
        Kind::Foreign { link, account } => Some((link, account)),
        _ => None,
    };
    direct_channel_id(account, peer.number, afar)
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
