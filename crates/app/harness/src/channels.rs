//! Every conversation bound to each place, and the open ones apart, left as each closes, for
//! `BoundHere`; `ThreadPlaces` and `OpenedAt` name the channel each was opened bound to.
use ::program::{Error, ExecCtx, QueryCtx, corrupt};
pub(crate) use harness_contract::{BoundConversation, ThreadPlace};

use messaging_trait::Address;
use store::{Item, KeyCodec as _, PageRequest, PageResponse, PageRows, Set};

use crate::state::{ALSO, MODEL_KEPT, THREADS};
use crate::threads::lasting;

use crate::{Asking, Place, ThreadRow};

pub(crate) const BY_CHANNEL: Set<(String, u64)> = Set::new("by-channel/");
pub(crate) const INDEXED: Item<Vec<u8>> = Item::new("by-channel-indexed");
pub(crate) const INDEX_DONE: Item<bool> = Item::new("by-channel-done");
pub(crate) const OPEN_AT: Set<(String, u64)> = Set::new("open-at/");
pub(crate) const OPEN_ROOMS: Set<(u64, String)> = Set::new("open-room/");
pub(crate) const OPEN_FILLED: Item<Vec<u8>> = Item::new("open-at-filled");
pub(crate) const OPEN_FILL_DONE: Item<bool> = Item::new("open-at-done");

pub(crate) fn bound_here(
    ctx: &QueryCtx,
    at: Address,
    page: &PageRequest,
) -> Result<PageResponse<BoundConversation>, Error> {
    let room = crate::timelines::of(&crate::place_names::address(ctx, at)?);
    OPEN_AT
        .range_of(ctx, &room, page)?
        .try_map(|(_, conversation)| standing(ctx, open_row(ctx, conversation)?))
}

pub(crate) fn standing_of(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageResponse<BoundConversation>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        let row = THREADS.get(ctx, &conversation)?;
        if let Some(row) = row.filter(|row| !row.closed) {
            items.push(standing(ctx, row)?);
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}

pub(crate) fn standing_at(
    ctx: &QueryCtx,
    mut links: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<(String, BoundConversation)>, Error> {
    links.sort();
    links.dedup();
    let listing = page.listing(ctx, PageRequest::scope_of(&links))?;
    let mut bound = Vec::new();
    for link in links {
        let Some(room) = worked_at(ctx, &link)? else {
            continue;
        };
        let open = OPEN_AT.scan(ctx, OPEN_AT.prefix_of(&room))?;
        for (_, conversation) in open {
            let at = (link.clone(), conversation);
            bound.push((at.key_bytes(), at));
        }
    }
    listing.reply(bound).try_map(|(link, conversation)| {
        let row = open_row(ctx, conversation)?;
        Ok((link, standing(ctx, row)?))
    })
}

/// The open conversations held for what a link names.
pub(crate) fn open_at_link(
    ctx: &QueryCtx,
    link: &str,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let Some(room) = worked_at(ctx, link)? else {
        return Ok(PageResponse {
            height: ctx.env().height,
            items: Vec::new(),
            next: None,
        });
    };
    let open = OPEN_AT.range_of(ctx, &room, page)?;
    Ok(open.map(|(_, conversation)| conversation))
}

pub(crate) fn links_of(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageRows<(u64, String)>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let network = crate::agents::network(ctx)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        let opened = lasting(ctx, conversation)?;
        let place = opened.and_then(|one| opened_bound(&one.place, &one.title));
        let link = place.and_then(|place| works_on(ctx, &network, &place));
        items.extend(link.map(|link| (conversation, link)));
    }
    Ok(PageRows {
        items,
        next: selected.next,
    })
}

fn works_on(ctx: &QueryCtx, network: &str, place: &Place) -> Option<String> {
    let resource = match place {
        Place::Resource { .. } | Place::Part { .. } => place.resource(),
        Place::Channel { .. } | Place::Thread { .. } => return None,
    };
    let label = crate::messages::described(ctx, &Address::of(resource.clone()))
        .ok()??
        .label?;
    let path = crate::messages::path_in(ctx, &resource, &label.path)?;
    Some(format!("duck://{network}/{path}"))
}

fn worked_at(ctx: &QueryCtx, link: &str) -> Result<Option<String>, Error> {
    let Some((at, None)) = crate::messages::named(ctx, link)? else {
        return Ok(None);
    };
    let room = crate::timelines::of(&at);
    let is_a_chat_room = !room.starts_with('/');
    Ok((!is_a_chat_room).then_some(room))
}

fn open_row(ctx: &QueryCtx, conversation: u64) -> Result<ThreadRow, Error> {
    THREADS.get(ctx, &conversation)?.ok_or_else(|| {
        corrupt(
            "open-at",
            &conversation.to_be_bytes(),
            "a place names a conversation that is gone",
        )
    })
}

fn standing(ctx: &QueryCtx, row: ThreadRow) -> Result<BoundConversation, Error> {
    let conversation = row.id;
    let works_unasked = row.asking == Asking::Idle && crate::sessions::is_at_work(ctx, &row)?;
    let asking = match works_unasked {
        true => Asking::Running,
        false => row.asking,
    };
    Ok(BoundConversation {
        conversation,
        agent: row.agent,
        asking,
        opened: row.opened,
        last_time: row.last_time,
        kept: MODEL_KEPT.get(ctx, &conversation)?,
        waiting: crate::under_way::waited(ctx, conversation)?,
    })
}

pub(crate) fn bound_title(id: u64, place: &Place) -> String {
    format!("conversation {id}, bound to {}", place.words())
}

pub(crate) fn bound(ctx: &ExecCtx, place: &Place, conversation: u64) {
    BY_CHANNEL.insert(ctx, &(place.room(), conversation));
    open_at(ctx, place, conversation);
}

fn open_at(ctx: &ExecCtx, place: &Place, conversation: u64) {
    OPEN_AT.insert(ctx, &(place.room(), conversation));
    OPEN_ROOMS.insert(ctx, &(conversation, place.room()));
}

pub(crate) fn left(ctx: &ExecCtx, place: &Place, conversation: u64) {
    OPEN_AT.remove(ctx, &(place.room(), conversation));
    OPEN_ROOMS.remove(ctx, &(conversation, place.room()));
}

pub(crate) fn closed(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    for (_, room) in OPEN_ROOMS.scan(ctx, OPEN_ROOMS.prefix_of(&conversation))? {
        OPEN_AT.remove(ctx, &(room.clone(), conversation));
        OPEN_ROOMS.remove(ctx, &(conversation, room));
    }
    Ok(())
}

pub(crate) fn reopened(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    if let Some(place) = opened_bound(&row.place, &row.title) {
        open_at(ctx, &place, row.id);
    }
    for (_, place) in ALSO.scan(ctx, ALSO.prefix_of(&row.id))? {
        open_at(ctx, &place, row.id);
    }
    Ok(())
}

pub(crate) fn fill_open_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "filling the open conversations of each place needs a nonzero page limit",
        ));
    }
    if OPEN_FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let batch = THREADS.batch(ctx, OPEN_FILLED.get(ctx)?.as_deref(), limit)?;
    for (_, row) in batch.rows {
        if !row.closed {
            reopened(ctx, &row)?;
        }
    }
    match batch.next {
        Some(next) => {
            OPEN_FILLED.put(ctx, &next);
            Ok(true)
        }
        None => {
            OPEN_FILL_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

pub(crate) fn opened_bound(place: &str, title: &str) -> Option<Place> {
    let place = Place::of_key(place)?;
    let is_bound = title.ends_with(&format!(", bound to {}", place.words()));
    is_bound.then_some(place)
}

pub(crate) fn places(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageResponse<ThreadPlace>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        if let Some(one) = lasting(ctx, conversation)? {
            items.push(ThreadPlace {
                conversation,
                agent: one.agent,
                channel: opened_bound(&one.place, &one.title).map(|place| place.room()),
            });
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "indexing conversations by channel needs a nonzero page limit",
        ));
    }
    if INDEX_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let batch = THREADS.batch(ctx, INDEXED.get(ctx)?.as_deref(), limit)?;
    for (id, row) in batch.rows {
        if let Some(place) = opened_bound(&row.place, &row.title) {
            BY_CHANNEL.insert(ctx, &(place.room(), id));
        }
        for (_, place) in ALSO.scan(ctx, ALSO.prefix_of(&id))? {
            BY_CHANNEL.insert(ctx, &(place.room(), id));
        }
    }
    match batch.next {
        Some(next) => {
            INDEXED.put(ctx, &next);
            Ok(true)
        }
        None => {
            INDEX_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}
