//! Whose a room is now. Its row names who opened it and takes its owner's writes alone, so when the
//! ownership program hands the room to another, chat hears of it and keeps that owner here until
//! the row is written again. A direct room stays its two people's.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use ownership_contract::{KeyEvent, acting_account, owner_of, recorded_owner};
use store::Map;

use crate::state::{CHANNELS, ChannelId};
use crate::{ChannelRow, Op, is_direct};

pub(crate) const HANDED_TO: Map<ChannelId, Principal> = Map::new("handed-to/");

fn deliver() -> Vec<u8> {
    let event = KeyEvent::Transferred { key: Vec::new() };
    abi::encode(&Op::Transferred { event })[..1].to_vec()
}

pub(crate) fn watch(ctx: &ExecCtx) -> Result<(), Error> {
    ownership_contract::watch(ctx, deliver()).map(drop)
}

pub(crate) fn as_owned(ctx: &QueryCtx, row: ChannelRow) -> Result<ChannelRow, Error> {
    Ok(match HANDED_TO.get(ctx, &row.id)? {
        Some(owner) => ChannelRow { owner, ..row },
        None => row,
    })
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

pub(crate) fn heard(ctx: &ExecCtx, event: KeyEvent) -> Result<(), Error> {
    let KeyEvent::Transferred { key } = event;
    if !CHANNELS.owns(&key) {
        return Ok(());
    }
    let Some(row) = CHANNELS.get(ctx, &CHANNELS.key_of(&key)?)? else {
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
    if after.is_none() {
        watch(ctx)?;
    }
    let rooms = CHANNELS.batch(ctx, after.as_deref(), limit)?;
    for (_, row) in &rooms.rows {
        read_again(ctx, row)?;
    }
    Ok(rooms.next)
}
