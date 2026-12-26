//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::asks::{index_choices_page, note_open_page};
use crate::state::{CHOSEN, OPEN_ASKS, OPEN_NOTED};
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const ASKS: &[&str] = &[abi::role::APPROVALS, notifications_contract::ROLE];

pub(crate) const MOVES: &[Move] = &[
    Move::new("open asks apart", |ctx, _| {
        Ok(moves::more(!note_open_page(ctx, 100)?))
    })
    .whole_at(OPEN_NOTED.table(), |ctx| OPEN_NOTED.begun(ctx))
    .refilling(&[OPEN_ASKS.table()]),
    Move::new("asks as choices", |ctx, after| {
        index_choices_page(ctx, &page(after, 50))
    })
    .into(&[CHOSEN.table()]),
    Move::new("offers that let no one read let go", |ctx, after| {
        Ok(moves::clear(ctx, &["o/", "t/"], after, 200))
    })
    .out_of(&["o/", "t/"]),
];

pub(crate) fn open_lane(ctx: &ExecCtx) -> Result<(), Error> {
    halo_contract::open_lane(ctx, crate::lane::LANE, halo_contract::Class::Client)
}

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    open_lane(ctx)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
