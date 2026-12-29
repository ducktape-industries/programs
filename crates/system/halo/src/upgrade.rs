//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use halo_contract::tables::{MAY, OPEN_SLOTS, OWNER_GRANTS};
use moves::Move;

use crate::Op;
use crate::may::{self, ALL_SAID, all_said};
use crate::open_slots::{ALL_NOTED, all_noted, note_a_page};
use crate::placements::{
    ASKING, CHAIN_PLACES, CODES, NODES_SEEDED, PLACED, askings_noted, codes_dropped,
    owned_nodes_given_accounts, owners_seeded, unslotted_taken_away,
};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move::new("placements before slots", |ctx, after| {
        unslotted_taken_away(ctx, moves::row(after), PAGE)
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
    Move::new(
        "accounts of nodes owned before a claim gave one",
        |ctx, after| owned_nodes_given_accounts(ctx, moves::row(after), PAGE),
    ),
    Move::new("slots open to everyone", |ctx, after| {
        note_a_page(ctx, moves::row(after), PAGE)
    })
    .refilling(&[OPEN_SLOTS.table()])
    .whole_at(ALL_NOTED.table(), all_noted),
    Move::new("nodes that ask for an owner", |ctx, after| {
        askings_noted(ctx, moves::row(after), PAGE)
    })
    .into(&[ASKING.table()]),
    Move::new(
        "what each computer's owner lets a program do",
        |ctx, after| may::note_a_page(ctx, moves::row(after), PAGE),
    )
    .into(&[MAY.table()])
    .whole_at(ALL_SAID.table(), all_said),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
