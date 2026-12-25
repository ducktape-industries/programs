//! What an upgrade does before anyone meets the new code: each commit an earlier build voided gets a
//! run of its own, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{VOIDED, VOIDED_ALONE, voided_alone_page};

pub(crate) const MOVES: &[Move] =
    &[Move::new(VOIDED_ALONE, voided_alone_page).into(&[VOIDED.table()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
