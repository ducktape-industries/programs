//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::change_lists::note_page;
use crate::collect::link_page;
use crate::listing::index_repos;
use crate::state::WATCHERS;
use crate::told::tell_reviews_page;

pub(crate) const ASKS: &[&str] = &[notifications_contract::ROLE];

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "staged squashes by place",
        page: |ctx, _| Ok(moves::more(crate::line::keep_staged_by_place(ctx, 100)?)),
    },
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
    Move {
        name: "changes by state and author",
        page: |ctx, _| Ok(moves::more(!note_page(ctx, 100)?)),
    },
    Move {
        name: "commits and tags linked",
        page: link_page,
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::conversation::discuss(ctx);
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
