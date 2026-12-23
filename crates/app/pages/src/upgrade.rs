//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::history::index_history_page;
use crate::kept::{index_writers_page, retell_kept_page};
use crate::rules::let_parents_go;
use crate::search::index_words_until;
use crate::workspace::register_existing_page;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const WORD_ROWS_A_PAGE: usize = 500;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "history by block",
        page: |ctx, after| index_history_page(ctx, page(after, 50)),
    },
    Move {
        name: "words",
        page: |ctx, after| index_words_until(ctx, after, WORD_ROWS_A_PAGE),
    },
    Move {
        name: "writers",
        page: |ctx, _| Ok(moves::more(!index_writers_page(ctx, 20)?)),
    },
    Move {
        name: "who reads a kept page",
        page: |ctx, after| retell_kept_page(ctx, page(after, 50)),
    },
    Move {
        name: "pages in the workspace",
        page: |ctx, after| register_existing_page(ctx, page(after, 50)),
    },
    Move {
        name: "parents let go",
        page: let_parents_go,
    },
    Move {
        name: "order by place let go",
        page: |ctx, _| Ok(moves::clear(ctx, "tree/", 200)),
    },
    Move {
        name: "spots let go",
        page: |ctx, _| Ok(moves::clear(ctx, "spot/", 200)),
    },
    Move {
        name: "comments handed to conversations",
        page: |ctx, after| Ok(moves::more(crate::discussed::hand_over(ctx, after)?)),
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::kept::keep(ctx);
    crate::discussed::discuss(ctx)?;
    carry_on(ctx)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
