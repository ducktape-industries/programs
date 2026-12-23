//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::levels::into_one_order_page;

pub(crate) const MOVES: &[Move] = &[Move {
    name: "folders and entries in one order",
    page: |ctx, _| Ok(moves::more(into_one_order_page(ctx, 100)?)),
}];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
