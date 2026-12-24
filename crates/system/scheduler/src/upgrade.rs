//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "index of programs named let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named/", 200)),
    },
    Move {
        name: "walk of that index let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named-walk", 200)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
