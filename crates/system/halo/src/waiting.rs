//! The nodes no account claimed yet: any key lists itself, so the ones that wait stand at places used
//! again in turn, and as many are kept as there are places.
use ::program::{Error, ExecCtx};
use halo_contract::WAITING_PLACES;
use store::{Item, Map};

use crate::placements::forget;

pub(crate) const WAITING: Map<u64, Vec<u8>> = Map::new("waiting/");
pub(crate) const WAITS_AT: Map<Vec<u8>, u64> = Map::new("waits-at/");
pub(crate) const NEXT_WAITING: Item<u64> = Item::new("next-waiting");

pub(crate) fn keep_a_place(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    if WAITS_AT.get(ctx, key)?.is_some() {
        return Ok(());
    }
    let turn = NEXT_WAITING.get(ctx)?.unwrap_or(0);
    NEXT_WAITING.put(ctx, &(turn + 1));
    let place = turn % WAITING_PLACES;
    if let Some(older) = WAITING.get(ctx, &place)? {
        WAITS_AT.remove(ctx, &older);
        forget(ctx, older)?;
    }
    WAITING.put(ctx, &place, key);
    WAITS_AT.put(ctx, key, &place);
    Ok(())
}

pub(crate) fn leave_the_place(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    if let Some(place) = WAITS_AT.get(ctx, key)? {
        WAITS_AT.remove(ctx, key);
        WAITING.remove(ctx, &place);
    }
    Ok(())
}
