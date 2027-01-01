//! The rooms that are not archived, noted as each room's row is written, and the list a reader's
//! chat shows from them. The rooms written before are noted a page a run, once; until then the
//! list is read off every room.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx, invalid};
use store::{PageRequest, PageResponse};

use crate::state::{CHANNELS, JoinWalk, MEMBERS, OPENED, OPENED_NOTED};
use crate::whose::as_it_stands;
use crate::{ChannelRow, Principal, Room, is_direct};

pub(crate) fn keep(ctx: &ExecCtx, channel: &ChannelRow) -> Result<(), Error> {
    let was = crate::state::room(ctx, &channel.id)?;
    rewrite(ctx, was.as_ref(), channel)
}

/// `was` is the room as it stood until this run.
pub(crate) fn rewrite(
    ctx: &ExecCtx,
    was: Option<&ChannelRow>,
    channel: &ChannelRow,
) -> Result<(), Error> {
    crate::whose::write(ctx, channel)?;
    crate::whose::HANDED_TO.remove(ctx, &channel.id);
    let now = crate::state::channel(ctx, &channel.id)?;
    lists(ctx, was, &now);
    Ok(())
}

/// Every list the room is in and every name it is found by, as it stands now.
pub(crate) fn lists(ctx: &ExecCtx, was: Option<&ChannelRow>, now: &ChannelRow) {
    crate::finding::rewrite(ctx, was, now);
    crate::shown::note(ctx, now);
    note(ctx, now);
}

fn note(ctx: &ExecCtx, channel: &ChannelRow) {
    match channel.archived {
        true => OPENED.remove(ctx, &channel.id),
        false => OPENED.insert(ctx, &channel.id),
    }
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("limit is how many rooms a run notes: at least 1"));
    }
    let after = match OPENED_NOTED.get(ctx)? {
        Some(JoinWalk::Done) => return Ok(false),
        Some(JoinWalk::After(key)) => Some(key),
        None => None,
    };
    let page = CHANNELS.batch(ctx, after.as_deref(), limit)?;
    for (_, channel) in page.rows {
        note(ctx, &as_it_stands(ctx, channel)?);
    }
    let goes_on = page.next.is_some();
    let reached = page.next.map_or(JoinWalk::Done, JoinWalk::After);
    OPENED_NOTED.put(ctx, &reached);
    Ok(goes_on)
}

pub(crate) fn rooms(
    ctx: &QueryCtx,
    reader: Option<&Principal>,
    page: &PageRequest,
    heads: bool,
) -> Result<PageResponse<Room>, Error> {
    let ids = match crate::shown::NOTED.whole(ctx)? {
        true => crate::shown::to(ctx, reader, page)?.map(Some),
        false => CHANNELS.range(ctx, page)?.try_map(|(id, channel)| {
            let is_open = !as_it_stands(ctx, channel)?.archived;
            let shown = is_open & (!is_direct(&id) | seated(ctx, &id, reader));
            Ok(shown.then_some(id))
        })?,
    };
    let listed = ids.items.into_iter().flatten();
    Ok(PageResponse {
        height: ids.height,
        items: match heads {
            true => rooms_of(ctx, reader, listed)?,
            false => without_heads(ctx, reader, listed)?,
        },
        next: ids.next,
    })
}

fn without_heads(
    ctx: &QueryCtx,
    reader: Option<&Principal>,
    ids: impl IntoIterator<Item = String>,
) -> Result<Vec<Room>, Error> {
    let mut rooms = Vec::new();
    for id in ids {
        let Some(info) = crate::queries::channel(ctx, &id)? else {
            continue;
        };
        rooms.push(Room {
            seated: seated(ctx, &id, reader),
            info,
            head: None,
        });
    }
    Ok(rooms)
}

pub(crate) fn rooms_of(
    ctx: &QueryCtx,
    reader: Option<&Principal>,
    ids: impl IntoIterator<Item = String>,
) -> Result<Vec<Room>, Error> {
    let mut rooms = without_heads(ctx, reader, ids)?;
    let resources: Vec<_> = (rooms.iter())
        .map(|room| crate::discussed::resource(&room.info.channel.id))
        .collect();
    if resources.is_empty() {
        return Ok(rooms);
    }
    let heads = messaging_trait::heads(ctx, resources)?;
    let heads: BTreeMap<String, u64> = (heads.into_iter())
        .filter_map(|head| Some((head.at.resource.id, head.newest?)))
        .collect();
    for room in &mut rooms {
        let head = heads.get(&room.info.channel.id).copied();
        room.head = Some(head.unwrap_or(0));
    }
    Ok(rooms)
}

fn seated(ctx: &QueryCtx, id: &str, reader: Option<&Principal>) -> bool {
    reader.is_some_and(|reader| MEMBERS.has(ctx, &(id.to_owned(), reader.clone())))
}
