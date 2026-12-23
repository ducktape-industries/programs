//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "nodes that said they serve let go",
        page: |ctx, _| Ok(moves::clear(ctx, "node/", 200)),
    },
    Move {
        name: "who serves a service let go",
        page: |ctx, _| Ok(moves::clear(ctx, "serving/", 200)),
    },
    Move {
        name: "when a node last served let go",
        page: |ctx, _| Ok(moves::clear(ctx, "served/", 200)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
