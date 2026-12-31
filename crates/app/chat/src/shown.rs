//! Whose list shows a room: everyone's where the room is shared and open, each of its two people's
//! where it is direct, so a reader's list reads no direct room of others. The rooms from before are
//! noted a page a run; until then a list is read off every room.
use ::program::{Error, ExecCtx, QueryCtx};
use store::{Indexed, PageRequest, PageResponse, Set};

use crate::state::{CHANNELS, ChannelId, MEMBERS, every_room};
use crate::whose::as_it_stands;
use crate::{ChannelRow, Principal, is_direct};

pub(crate) const SHOWN: Set<(Option<Principal>, ChannelId)> = Set::new("shown/");
pub(crate) const NOTED: Indexed = Indexed::new("shown-noted");

pub(crate) fn note(ctx: &ExecCtx, channel: &ChannelRow) {
    if is_direct(&channel.id) {
        return;
    }
    let everyones = (None, channel.id.clone());
    match channel.archived {
        true => SHOWN.remove(ctx, &everyones),
        false => SHOWN.insert(ctx, &everyones),
    }
}

pub(crate) fn seated(ctx: &ExecCtx, id: &str, principal: &Principal) {
    if is_direct(id) {
        SHOWN.insert(ctx, &(Some(principal.clone()), id.to_owned()));
    }
}

pub(crate) fn unseated(ctx: &ExecCtx, id: &str, principal: &Principal) {
    if is_direct(id) {
        SHOWN.remove(ctx, &(Some(principal.clone()), id.to_owned()));
    }
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &CHANNELS, limit, |id, channel| {
        note(ctx, &as_it_stands(ctx, channel)?);
        if !is_direct(&id) {
            return Ok(());
        }
        for ((_, principal), _) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&id))? {
            seated(ctx, &id, &principal);
        }
        Ok(())
    })
}

pub(crate) fn to(
    ctx: &QueryCtx,
    reader: Option<&Principal>,
    page: &PageRequest,
) -> Result<PageResponse<ChannelId>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("shown", reader)))?;
    let whose = [Some(None), reader.cloned().map(Some)];
    listing.each(
        (0u8..).zip(whose.into_iter().flatten()),
        |_, whose, page| {
            let shown = SHOWN.range_of(ctx, &whose, page)?;
            Ok(shown.map(|(_, id)| id))
        },
    )
}

pub(crate) fn shared(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<ChannelId>, Error> {
    let everyone: Option<Principal> = None;
    if NOTED.whole(ctx)? {
        return Ok(SHOWN.range_of(ctx, &everyone, page)?.map(|(_, id)| id));
    }
    let listing = page.listing(ctx, SHOWN.key(&everyone))?;
    let every = every_room(ctx)?.into_iter();
    let open = every.filter(|(id, channel)| !is_direct(id) & !channel.archived);
    Ok(listing.reply(open.map(|(id, _)| (SHOWN.key(&(everyone.clone(), id.clone())), id))))
}

pub(crate) fn directs(
    ctx: &QueryCtx,
    reader: &Principal,
    page: &PageRequest,
) -> Result<PageResponse<ChannelId>, Error> {
    let whose = Some(reader.clone());
    if NOTED.whole(ctx)? {
        return Ok(SHOWN.range_of(ctx, &whose, page)?.map(|(_, id)| id));
    }
    let listing = page.listing(ctx, SHOWN.key(&whose))?;
    let sits_in = |id: &ChannelId| MEMBERS.has(ctx, &(id.clone(), reader.clone()));
    let every = CHANNELS.all(ctx)?.into_iter().map(|(id, _)| id);
    let directs = every.filter(|id| is_direct(id) && sits_in(id));
    Ok(listing.reply(directs.map(|id| (SHOWN.key(&(whose.clone(), id.clone())), id))))
}
