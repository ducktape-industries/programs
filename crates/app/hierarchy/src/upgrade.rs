//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::levels::into_one_order_page;
use crate::state::LEVELS;

const ARRIVALS: &[&str] = &["a/", "arrived", "r/"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("folders and entries in one order", |ctx, after| {
        into_one_order_page(ctx, moves::row(after), 100)
    })
    .out_of(&[LEVELS.prefix()]),
    Move::new("arrivals let go", |ctx, after| {
        Ok(moves::clear(ctx, ARRIVALS, after, 200))
    })
    .out_of(ARRIVALS),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
