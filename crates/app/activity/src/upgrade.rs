//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{count_days_page, index_page};

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "counts by program",
        page: |ctx, _| Ok(moves::more(!index_page(ctx, 500)?)),
    },
    Move {
        name: "frames by day",
        page: |ctx, _| Ok(moves::more(!count_days_page(ctx, 500)?)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
