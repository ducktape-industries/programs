//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use crate::tables::{MAY, OPEN_SLOTS, OWNER_GRANTS};
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::counts;
use crate::may::{self, ALL_SAID, all_said};
use crate::older::{self, FOR_OWNERS, OWNERS_SLOTS, SET_ASIDE};
use crate::open_slots::{ALL_NOTED, all_noted, note_a_page};
use crate::placements::{
    ASKING, CODES, PLACED, askings_noted, codes_dropped, owned_nodes_given_accounts,
    unslotted_taken_away,
};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;
/// A page asks identity about each agent under one owner, or reads one program's code.
const ONE_BY_ONE: u64 = 1;

pub(crate) const MOVES: &[Move] = &[
    Move::new("placements before slots", |ctx, after| {
        unslotted_taken_away(ctx, moves::row(after), PAGE)
    })
    .out_of(&[PLACED.prefix()]),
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
    Move::new(
        "whom each slot of its computer's owner answers",
        |ctx, after| older::lists_written_out(ctx, moves::row(after), ONE_BY_ONE),
    )
    .out_of(&[OWNERS_SLOTS.prefix()]),
    Move::new("what each computer takes by its slots", |ctx, after| {
        may::kept_with_slots(ctx, moves::row(after), PAGE)
    })
    .into(&[OWNER_GRANTS.table()]),
    Move::new(
        "what owners and the vote said beside placements",
        |ctx, after| Ok(older::rows_let_go(ctx, after, PAGE)),
    )
    .out_of(&[FOR_OWNERS.prefix(), SET_ASIDE.prefix()]),
    Move::new(
        "programs told what the others did on a computer",
        |ctx, after| counts::named_where_read(ctx, moves::row(after), ONE_BY_ONE),
    ),
    Move::new(
        "permissions still named in a program's code",
        |ctx, after| crate::surplus::of_earlier_code(ctx, moves::row(after), ONE_BY_ONE),
    ),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
