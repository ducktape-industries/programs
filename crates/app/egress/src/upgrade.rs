//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

pub(crate) const MOVES: &[Move] = &[
    Move::new("nodes that said they serve let go", |ctx, _| {
        Ok(moves::clear(ctx, "node/", 200))
    })
    .out_of(&["node/"]),
    Move::new("who serves a service let go", |ctx, _| {
        Ok(moves::clear(ctx, "serving/", 200))
    })
    .out_of(&["serving/"]),
    Move::new("when a node last served let go", |ctx, _| {
        Ok(moves::clear(ctx, "served/", 200))
    })
    .out_of(&["served/"]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
