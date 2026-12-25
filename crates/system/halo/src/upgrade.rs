//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use halo_contract::tables::OWNER_GRANTS;
use moves::Move;

use crate::Op;
use crate::placements::{
    CHAIN_PLACES, CODES, NODES_SEEDED, PLACED, codes_dropped, owners_seeded, unslotted_taken_away,
};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move::new("placements before slots", |ctx, after| {
        Ok(unslotted_taken_away(ctx, moves::row(after), PAGE)?.1)
    })
    .out_of(&[PLACED.prefix()]),
    Move::new("nodes their owners switch", |ctx, _| {
        Ok(moves::more(owners_seeded(ctx, PAGE)?))
    })
    .into(&[OWNER_GRANTS.table(), CHAIN_PLACES.table()])
    .clearing(&[NODES_SEEDED.table()]),
    Move::new("codes the vote approved", |ctx, after| {
        codes_dropped(ctx, after, PAGE)
    })
    .out_of(&[CODES.prefix()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
