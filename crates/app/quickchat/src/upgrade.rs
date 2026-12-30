//! What an upgrade does with the rows earlier builds kept: the newest quickchat each account opened with
//! an agent becomes the one it has going, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::note_going_page;
use crate::state::GOING;

pub(crate) const MOVES: &[Move] = &[Move::new("quickchats going with each agent", |ctx, after| {
    note_going_page(ctx, after.as_deref(), 100)
})
.into(&[GOING.table()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
