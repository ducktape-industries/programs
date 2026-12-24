//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::state::{PLACE_WATCHERS, POST_WATCHERS, ROOM_WORDS, WORDS};

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "who takes part",
        page: |ctx, after| crate::discussion::fill_until(ctx, after, 200),
    },
    Move {
        name: "who replied let go",
        page: |ctx, _| Ok(moves::clear(ctx, "participant/", 200)),
    },
    Move {
        name: "who was mentioned let go",
        page: |ctx, _| Ok(moves::clear(ctx, "mentioned/", 200)),
    },
    Move {
        name: "top levels heard let go",
        page: |ctx, _| Ok(moves::clear(ctx, "hearing-top-level/", 200)),
    },
    Move {
        name: "turns retired",
        page: |ctx, _| Ok(moves::more(crate::retired::retire_page(ctx, 20)?)),
    },
    Move {
        name: "account seats",
        page: |ctx, _| Ok(moves::more(crate::seats::index_page(ctx, 20)?)),
    },
    Move {
        name: "links by thread",
        page: |ctx, _| Ok(moves::more(crate::thread_links::index_page(ctx, 100)?)),
    },
    Move {
        name: "writers by place",
        page: |ctx, _| Ok(moves::more(!crate::writers::note_page(ctx, 100)?)),
    },
    Move {
        name: "newest post of each writer let go",
        page: |ctx, _| Ok(moves::clear(ctx, "posted/", 200)),
    },
    Move {
        name: "place watches let go",
        page: |ctx, _| Ok(moves::clear(ctx, PLACE_WATCHERS.prefix(), 200)),
    },
    Move {
        name: "post watches let go",
        page: |ctx, _| Ok(moves::clear(ctx, POST_WATCHERS.prefix(), 200)),
    },
    Move {
        name: "who spoke and what started",
        page: |ctx, after| crate::started::fill(ctx, after, 100),
    },
    Move {
        name: "messages that hold a file",
        page: |ctx, after| crate::attached::fill(ctx, after, 200),
    },
    Move {
        name: WORDS.walk(),
        page: |ctx, after| WORDS.bring(ctx, after),
    },
    Move {
        name: ROOM_WORDS.walk(),
        page: |ctx, after| ROOM_WORDS.bring(ctx, after),
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
