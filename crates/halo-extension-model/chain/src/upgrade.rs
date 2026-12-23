//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "accounts into the pool",
        page: |ctx, after| crate::accounts_moved(ctx, after, PAGE),
    },
    Move {
        name: "switches",
        page: |ctx, _| Ok(moves::clear(ctx, crate::MEMBERS.prefix(), PAGE)),
    },
    Move {
        name: "last picks",
        page: |ctx, _| Ok(moves::clear(ctx, crate::USED.prefix(), PAGE)),
    },
    Move {
        name: "nodes passed over",
        page: |ctx, _| Ok(moves::clear(ctx, crate::UNHEARD.prefix(), PAGE)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
