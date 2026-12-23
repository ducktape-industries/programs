//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{index_page, pictures_held};

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "accounts by program named",
        page: |ctx, _| Ok(moves::more(!index_page(ctx, 500)?)),
    },
    Move {
        name: "pictures held",
        page: |ctx, after| pictures_held(ctx, after, 100),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
