//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::asked::{UNDER, index, who_asked};
use crate::askers::ASKERS;

pub(crate) const MOVES: &[Move] = &[
    Move::new("asks by what they change", index).refilling(&[UNDER.table()]),
    Move::new("newest ask of a kind let go", |ctx, after| {
        Ok(moves::clear(ctx, &["asked-newest/"], after, 200))
    })
    .out_of(&["asked-newest/"]),
    Move::new("number of the last report let go", |ctx, after| {
        Ok(moves::clear(ctx, &["reports"], after, 1))
    })
    .out_of(&["reports"]),
    Move::new("who asked and hears the end", who_asked).into(&[ASKERS.table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    crate::hearing::hear_identity(ctx);
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
