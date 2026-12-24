//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::finding::list_page;
use crate::rules::pictures_held;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "accounts by name, runner and sort",
        page: |ctx, _| Ok(moves::more(!list_page(ctx, 500)?)),
    },
    Move {
        name: "pictures held",
        page: |ctx, after| pictures_held(ctx, after, 100),
    },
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
