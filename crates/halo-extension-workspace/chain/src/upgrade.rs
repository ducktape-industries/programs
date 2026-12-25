//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::{Op, reach};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[Move::new("reaches by who set them", |ctx, after| {
    reach::migrate(ctx, moves::row(after), PAGE)
})
.out_of(&[reach::BEFORE.prefix()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
