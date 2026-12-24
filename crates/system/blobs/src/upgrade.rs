//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run. Core owns the ops blobs takes, so the run it books is `Index`.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;

const PAGE: u64 = 1024;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "claims by putter and blob",
        page: |ctx, _| Ok(moves::more(!crate::rules::index_page(ctx, PAGE)?)),
    },
    Move {
        name: "walk of bundles by putter let go",
        page: |ctx, _| Ok(moves::clear(ctx, "indexed", PAGE)),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::Index { limit: PAGE })
}
