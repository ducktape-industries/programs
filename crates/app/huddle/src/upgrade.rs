//! What an upgrade does with the rows earlier builds kept: the room or thread a call was held in, by its
//! id, becomes that address. What is on now is moved as the code lands, since people are in those calls,
//! and where the calls that are over were held a page a run.
use ::program::{Error, ExecCtx, Range};
use moves::Move;
use store::Map;

use crate::state::{HELD, ON, spot};
use crate::{Op, Place, places};

/// The newest call started in each room and in each thread there.
pub(crate) const HERE: Map<(String, Option<u64>), String> = Map::new("here/");
/// Where each call was held.
pub(crate) const PLACES: Map<String, Place> = Map::new("place/");

const AT_ONCE: u64 = 200;

pub(crate) const MOVES: &[Move] = &[
    Move::new("calls on now by address", |ctx, _| on_now(ctx))
        .into(&[ON.table()])
        .out_of(&[HERE.prefix()])
        .part_of_landing(),
    Move::new("where calls were held by address", |ctx, _| held_page(ctx))
        .into(&[HELD.table()])
        .out_of(&[PLACES.prefix()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}

fn on_now(ctx: &ExecCtx) -> Result<Option<Vec<u8>>, Error> {
    for (row, id) in HERE.all(ctx)? {
        HERE.remove(ctx, &row);
        let (channel, thread) = row;
        if let Some(at) = places::address(ctx, &Place { channel, thread }) {
            HELD.put(ctx, &id, &at);
            ON.put(ctx, &spot(&at), &id);
        }
    }
    Ok(None)
}

fn held_page(ctx: &ExecCtx) -> Result<Option<Vec<u8>>, Error> {
    let page = PLACES.scan(ctx, Range::prefix(PLACES.prefix()).limit(AT_ONCE))?;
    let more = page.len() as u64 == AT_ONCE;
    for (id, place) in page {
        PLACES.remove(ctx, &id);
        if let Some(at) = places::address(ctx, &place) {
            HELD.put(ctx, &id, &at);
        }
    }
    Ok(moves::more(more))
}
