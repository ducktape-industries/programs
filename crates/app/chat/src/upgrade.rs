//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::finding::{BY_NAME, NOTED};
use crate::state::{OPENED, OPENED_NOTED};
use crate::workspace::register_existing_page;
use crate::{Op, PageRequest, shown, whose};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const ASKS: &[&str] = &[hierarchy_contract::ROLE];

const ROOMS_HANDED_ON: &str = "rooms handed to another owner";

pub(crate) const MOVES: &[Move] = &[
    Move::new("rooms in the workspace", |ctx, after| {
        register_existing_page(ctx, page(after, 50))
    }),
    Move::new("rooms not archived", |ctx, _| {
        Ok(moves::more(crate::opened::note_page(ctx, 100)?))
    })
    .whole_at(OPENED_NOTED.table())
    .refilling(&[OPENED.table()]),
    Move::new("history handed to conversations", |ctx, after| {
        Ok(moves::more(crate::discussed::hand_over(ctx, after)?))
    }),
    Move::new("rooms by name", |ctx, _| {
        Ok(moves::more(!crate::finding::note_page(ctx, 50)?))
    })
    .whole_at(NOTED.table())
    .refilling(&[BY_NAME.table()]),
    Move::new("rooms by whose list shows them", |ctx, _| {
        Ok(moves::more(!shown::note_page(ctx, 50)?))
    })
    .whole_at(shown::NOTED.table())
    .refilling(&[shown::SHOWN.table()]),
    Move::new(ROOMS_HANDED_ON, |ctx, after| whose::page(ctx, after, 50))
        .refilling(&[whose::HANDED_TO.table()]),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::discussed::discuss(ctx)?;
    let is_told_only_from_now = whose::has_hand_overs_told(ctx)?;
    if is_told_only_from_now {
        moves::begin_again(ctx, MOVES, ROOMS_HANDED_ON);
    }
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
