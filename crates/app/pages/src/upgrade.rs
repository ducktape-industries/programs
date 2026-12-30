//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, Range, wrong_state};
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

/// Where an early build kept comments itself, and how far they had been handed over.
const OLD_COMMENTS: [&[u8]; 7] = [
    b"notes/",
    b"follower/",
    b"threads/",
    b"resolved/",
    b"onblock/",
    b"answered/",
    b"handed-through",
];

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

/// Refuses this code on a network whose pages still keep comments: the one it runs hands them over
/// first, and none is lost.
fn holds_no_comments(ctx: &ExecCtx) -> Result<(), Error> {
    for prefix in OLD_COMMENTS {
        let first = ctx.scan(Range::prefix(prefix).limit(1));
        if !first.is_empty() {
            return Err(wrong_state(
                "Pages still keeps comments itself here. Take the version before this one first: it \
                 hands them over, and none is lost.",
            ));
        }
    }
    Ok(())
}

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    holds_no_comments(ctx)?;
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
