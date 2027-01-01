//! Whose a room is now. Its row names who opened it and takes its owner's writes alone, so when the
//! ownership program hands the room to another, chat hears of it (the trait
//! `resource`) and keeps that owner here until
//! the row is written again. A direct room stays its two people's.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use ownership_role::{acting_account, owner_of, recorded_owner};
use store::Map;

use crate::networks::LEFT;
use crate::state::{CHANNELS, ChannelId};
use crate::{ChannelRow, is_direct};

pub(crate) const HANDED_TO: Map<ChannelId, Principal> = Map::new("handed-to/");

/// The room by its row and by what chat has heard since that was written.
pub(crate) fn as_it_stands(ctx: &QueryCtx, row: ChannelRow) -> Result<ChannelRow, Error> {
    let handed_to = HANDED_TO.get(ctx, &row.id)?;
    let is_left = LEFT.has(ctx, &row.id);
    Ok(ChannelRow {
        owner: handed_to.unwrap_or(row.owner),
        archived: row.archived | is_left,
        ..row
    })
}

/// Writes the room's row. Whether a room is archived is for [`crate::ops::set_archived`] alone to say, so
/// one that is only put away ([`LEFT`]) keeps in its row what its owner had said before.
pub(crate) fn write(ctx: &ExecCtx, room: &ChannelRow) -> Result<(), Error> {
    let put_away = CHANNELS
        .get(ctx, &room.id)?
        .filter(|_| LEFT.has(ctx, &room.id));
    let row = ChannelRow {
        archived: put_away.map_or(room.archived, |before| before.archived),
        ..room.clone()
    };
    CHANNELS.put(ctx, &room.id, &row);
    Ok(())
}

fn owner_on_record(ctx: &QueryCtx, row: &ChannelRow) -> Result<Principal, Error> {
    let recorded = recorded_owner(ctx, crate::owned_key(&row.id))?;
    let handed_on = recorded.filter(|owner| *owner != owner_of(&row.owner, &ctx.env().program));
    let Some(holder) = handed_on else {
        return Ok(row.owner.clone());
    };
    let account = acting_account(ctx, &holder)?;
    Ok(account.map_or(Principal::Root, Principal::Account))
}

fn read_again(ctx: &ExecCtx, row: &ChannelRow) -> Result<(), Error> {
    if is_direct(&row.id) {
        return Ok(());
    }
    let owner = owner_on_record(ctx, row)?;
    match owner == row.owner {
        true => HANDED_TO.remove(ctx, &row.id),
        false => HANDED_TO.put(ctx, &row.id, &owner),
    }
    Ok(())
}

pub(crate) fn changed_hands(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
    if !CHANNELS.owns(key) {
        return Ok(());
    }
    let Some(row) = CHANNELS.get(ctx, &CHANNELS.key_of(key)?)? else {
        return Ok(());
    };
    read_again(ctx, &row)?;
    crate::discussed::retell(ctx, &row.id);
    Ok(())
}

pub(crate) fn page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let rooms = CHANNELS.batch(ctx, after.as_deref(), limit)?;
    for (_, row) in &rooms.rows {
        read_again(ctx, row)?;
    }
    Ok(rooms.next)
}
