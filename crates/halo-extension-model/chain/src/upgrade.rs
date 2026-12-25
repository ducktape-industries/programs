//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move::new("accounts into the pool", |ctx, after| {
        crate::accounts_moved(ctx, after, PAGE)
    })
    .out_of(&[crate::BEFORE.prefix()]),
    Move::new("switches", |ctx, _| {
        Ok(moves::clear(ctx, crate::MEMBERS.prefix(), PAGE))
    })
    .out_of(&[crate::MEMBERS.prefix()]),
    Move::new("last picks", |ctx, _| {
        Ok(moves::clear(ctx, crate::USED.prefix(), PAGE))
    })
    .out_of(&[crate::USED.prefix()]),
    Move::new("nodes passed over", |ctx, _| {
        Ok(moves::clear(ctx, crate::UNHEARD.prefix(), PAGE))
    })
    .out_of(&[crate::UNHEARD.prefix()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
