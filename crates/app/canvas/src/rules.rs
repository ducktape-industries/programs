//! The rooms' tables and what a push checks and writes: each room's clock, and its diffs keyed
//! by room and clock.
use ::program::{Error, ExecCtx, QueryCtx, capacity, invalid};
use store::Map;

use crate::Entry;

pub(crate) const CLOCKS: Map<String, u64> = Map::new("clock/");
pub(crate) const DIFFS: Map<(String, u64), String> = Map::new("diff/");

pub(crate) fn push(ctx: &ExecCtx, room: String, diff: String) -> Result<(), Error> {
    if room.is_empty() {
        return Err(invalid("a room needs a name"));
    }
    let last = CLOCKS.get(ctx, &room)?.unwrap_or_default();
    let Some(next) = last.checked_add(1) else {
        return Err(capacity(format!("room {room} has no clock left")));
    };
    CLOCKS.put(ctx, &room, &next);
    DIFFS.put(ctx, &(room, next), &diff);
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

pub(crate) fn since(ctx: &QueryCtx, room: String, after: u64) -> Result<Vec<Entry>, Error> {
    let past = DIFFS.key(&(room.clone(), after));
    let rows = DIFFS.scan(ctx, DIFFS.prefix_of(&room).after(past))?;
    Ok(rows
        .into_iter()
        .map(|((_, clock), diff)| Entry { clock, diff })
        .collect())
}

pub(crate) fn clock(ctx: &QueryCtx, room: String) -> Result<u64, Error> {
    Ok(CLOCKS.get(ctx, &room)?.unwrap_or_default())
}
