//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::listing::index_repos;
use crate::state::WATCHERS;
use crate::told::tell_reviews_page;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "reviews asked, told",
        page: |ctx, after| tell_reviews_page(ctx, after, None),
    },
    Move {
        name: "repositories listed",
        page: |ctx, _| Ok(moves::more(!index_repos(ctx, 128)?)),
    },
    Move {
        name: "watches let go",
        page: |ctx, _| Ok(moves::clear(ctx, WATCHERS.prefix(), 200)),
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::conversation::discuss(ctx);
    carry_on(ctx)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
