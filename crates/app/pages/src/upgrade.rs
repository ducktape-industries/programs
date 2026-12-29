//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::history::index_history_page;
use crate::kept::{index_writers_page, retell_kept_page};
use crate::rules::{note_newest_first_page, note_removed_page};
use crate::search::index_words_until;
use crate::state::{
    AUTHORS, BLOCK_RUNS, NEWEST_FIRST_NOTED, PLACED_NEWEST_FIRST, REMOVED_NEWEST_FIRST,
    TITLE_WORDS, WORDS, WRITERS, WRITTEN_THROUGH,
};
use crate::workspace::register_existing_page;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const WORD_ROWS_A_PAGE: usize = 100;

pub(crate) const ASKS: &[&str] = &[hierarchy_trait::NAME];

pub(crate) const MOVES: &[Move] = &[
    Move::new("history by block", |ctx, after| {
        index_history_page(ctx, page(after, 50))
    })
    .into(&[BLOCK_RUNS.table(), AUTHORS.table()]),
    Move::new("words", |ctx, after| {
        index_words_until(ctx, after, WORD_ROWS_A_PAGE)
    })
    .refilling(&[WORDS.table(), TITLE_WORDS.table()]),
    Move::new("writers", |ctx, _| {
        Ok(moves::more(!index_writers_page(ctx, 20)?))
    })
    .into(&[WRITERS.table(), WRITTEN_THROUGH.table()]),
    Move::new("who reads a kept page", |ctx, after| {
        retell_kept_page(ctx, page(after, 50))
    }),
    Move::new("pages in the workspace", |ctx, after| {
        register_existing_page(ctx, page(after, 50))
    }),
    Move::new("comments handed to conversations", |ctx, after| {
        Ok(moves::more(crate::discussed::hand_over(ctx, after)?))
    }),
    Move::new("pages newest first", |ctx, _| {
        Ok(moves::more(!note_newest_first_page(ctx, 200)?))
    })
    .whole_at(NEWEST_FIRST_NOTED.table(), |ctx| {
        NEWEST_FIRST_NOTED.begun(ctx)
    })
    .refilling(&[PLACED_NEWEST_FIRST.table()]),
    Move::new("removed pages by who may bring them back", |ctx, after| {
        note_removed_page(ctx, moves::row(after), 100)
    })
    .into(&[REMOVED_NEWEST_FIRST.table()]),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::discussed::offer_history(ctx)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)?;
    if moves::are_done(ctx, MOVES)? {
        hierarchy_trait::told_all(ctx);
    }
    Ok(())
}
