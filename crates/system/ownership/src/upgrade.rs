//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::note_switches;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "policies by the one switched to",
        page: |ctx, _| Ok(moves::more(!note_switches(ctx, 200)?)),
    },
    Move {
        name: "index of programs policies name let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named-policy/", 200)),
    },
    Move {
        name: "walk of that index let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named-policy-walk", 200)),
    },
    Move {
        name: "index of programs defaults name let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named-default/", 200)),
    },
    Move {
        name: "walk of defaults let go",
        page: |ctx, _| Ok(moves::clear(ctx, "named-default-walk", 200)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
