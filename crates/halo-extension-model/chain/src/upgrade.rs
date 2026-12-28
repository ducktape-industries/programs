//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move::new(
        "calls asked before their attempts were numbered",
        |ctx, after| crate::attempts::numbered(ctx, after, PAGE),
    ),
    Move::new("accounts into the pool", |ctx, after| {
        crate::accounts_moved(ctx, after, PAGE)
    })
    .out_of(&[crate::BEFORE.prefix()]),
    Move::new("switches", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::MEMBERS.prefix()], after, PAGE))
    })
    .out_of(&[crate::MEMBERS.prefix()]),
    Move::new("last picks", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::USED.prefix()], after, PAGE))
    })
    .out_of(&[crate::USED.prefix()]),
    Move::new("nodes passed over", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::UNHEARD.prefix()], after, PAGE))
    })
    .out_of(&[crate::UNHEARD.prefix()]),
    Move::new("google logins", |ctx, _| crate::google_logins_gone(ctx)),
    Move::new("accounts no adapter answers", |ctx, after| {
        crate::unanswering_gone(ctx, after, PAGE)
    }),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
