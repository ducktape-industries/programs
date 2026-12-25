//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{note_open_links, take_home};

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "open links by network",
        page: |ctx, _| Ok(moves::more(!note_open_links(ctx, 100)?)),
    },
    Move {
        name: "the id its genesis block gives",
        page: |ctx, _| {
            take_home(ctx)?;
            Ok(moves::more(false))
        },
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
