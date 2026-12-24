//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::workspace::register_existing_page;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const ASKS: &[&str] = &[hierarchy_contract::ROLE];

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "rooms in the workspace",
        page: |ctx, after| register_existing_page(ctx, page(after, 50)),
    },
    Move {
        name: "rooms not archived",
        page: |ctx, _| Ok(moves::more(crate::opened::note_page(ctx, 100)?)),
    },
    Move {
        name: "history handed to conversations",
        page: |ctx, after| Ok(moves::more(crate::discussed::hand_over(ctx, after)?)),
    },
    Move {
        name: "rooms by name",
        page: |ctx, _| Ok(moves::more(!crate::finding::note_page(ctx, 50)?)),
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::discussed::discuss(ctx)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
