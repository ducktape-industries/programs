//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::placements::{codes_dropped, owners_seeded, unslotted_taken_away};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "placements before slots",
        page: |ctx, _| Ok(moves::more(unslotted_taken_away(ctx, PAGE)?.1)),
    },
    Move {
        name: "nodes their owners switch",
        page: |ctx, _| Ok(moves::more(owners_seeded(ctx, PAGE)?)),
    },
    Move {
        name: "codes the vote approved",
        page: |ctx, _| Ok(moves::more(codes_dropped(ctx, PAGE)?)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
