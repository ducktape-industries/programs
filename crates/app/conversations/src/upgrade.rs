//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, Range, wrong_state};
use moves::Move;

use crate::Op;
use crate::attached::HOLDING;
use crate::started::STARTED;
use crate::state::{
    INVOLVED, INVOLVED_BY_TIP, ROOM_WORDS, SPOKEN, SPOKEN_BY_TIP, TAKING_PART, WORDS,
};
use crate::thread_links::THREAD_LINKS;
use crate::writers::{NOTED, WROTE};
use crate::{repliers, seats, thread_links};

const HANDING: &[u8] = b"handing/";

/// Refuses this code on a network where a program is still handing over the messages it kept itself:
/// the code it runs takes them in first, and none is lost.
pub(crate) fn holds_whole_histories(ctx: &ExecCtx) -> Result<(), Error> {
    match ctx.scan(Range::prefix(HANDING).limit(1)).is_empty() {
        true => Ok(()),
        false => Err(wrong_state(
            "A program is still handing over the messages it kept before Conversations did. Take the \
             version before this one first: it takes them in, and none is lost.",
        )),
    }
}

pub(crate) const MOVES: &[Move] = &[
    Move::new("who takes part", |ctx, after| {
        crate::discussion::fill_until(ctx, after, 200)
    })
    .into(&[
        TAKING_PART.table(),
        INVOLVED.table(),
        INVOLVED_BY_TIP.table(),
    ]),
    Move::new("who replied let go", |ctx, after| {
        Ok(moves::clear(ctx, &["participant/"], after, 200))
    })
    .out_of(&["participant/"]),
    Move::new("who was mentioned let go", |ctx, after| {
        Ok(moves::clear(ctx, &["mentioned/"], after, 200))
    })
    .out_of(&["mentioned/"]),
    Move::new("top levels heard let go", |ctx, after| {
        Ok(moves::clear(ctx, &["hearing-top-level/"], after, 200))
    })
    .out_of(&["hearing-top-level/"]),
    Move::new("turns retired", |ctx, after| {
        Ok(moves::clear(ctx, crate::retired::TABLES, after, 20))
    })
    .out_of(crate::retired::TABLES),
    Move::new("account seats", |ctx, _| {
        Ok(moves::more(crate::seats::index_page(ctx, 20)?))
    })
    .whole_at(seats::INDEXING.table(), |ctx| {
        seats::INDEXING.put(ctx, &seats::Indexing::Done)
    })
    .refilling(&[seats::SEATS.table()]),
    Move::new("links by thread", |ctx, _| {
        Ok(moves::more(crate::thread_links::index_page(ctx, 100)?))
    })
    .whole_at(thread_links::INDEXING.table(), |ctx| {
        thread_links::INDEXING.put(ctx, &thread_links::LinksIndexing::Done)
    })
    .refilling(&[THREAD_LINKS.table()]),
    Move::new("writers by place", |ctx, _| {
        Ok(moves::more(!crate::writers::note_page(ctx, 100)?))
    })
    .whole_at(NOTED.table(), |ctx| NOTED.begun(ctx))
    .refilling(&[WROTE.table()]),
    Move::new("repliers by thread", |ctx, _| {
        Ok(moves::more(!repliers::note_page(ctx, 100)?))
    })
    .whole_at(repliers::NOTED.table(), |ctx| repliers::NOTED.begun(ctx))
    .refilling(&[repliers::REPLIED.table()]),
    Move::new("newest post of each writer let go", |ctx, after| {
        Ok(moves::clear(ctx, &["posted/"], after, 200))
    })
    .out_of(&["posted/"]),
    Move::new("who spoke and what started", |ctx, after| {
        crate::started::fill(ctx, after, 100)
    })
    .refilling(&[SPOKEN_BY_TIP.table(), SPOKEN.table(), STARTED.table()]),
    Move::new("messages that hold a file", |ctx, after| {
        crate::attached::fill(ctx, after, 200)
    })
    .refilling(&[HOLDING.table()]),
    Move::new("pictures of the custom emoji held", |ctx, after| {
        crate::custom_emoji::hold_page(ctx, after, 100)
    }),
    Move::new("threads by their newest answer let go", |ctx, after| {
        Ok(moves::clear(ctx, &["answered/", "mls-swept"], after, 200))
    })
    .out_of(&["answered/", "mls-swept"]),
    Move::new(WORDS.walk(), |ctx, after| WORDS.bring(ctx, after)).into(&[WORDS.packs_table()]),
    Move::new(ROOM_WORDS.walk(), |ctx, after| ROOM_WORDS.bring(ctx, after))
        .into(&[ROOM_WORDS.packs_table()]),
];

/// A run of whatever is left: first of the words that wait, which every search reads.
pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    let has_brought_words = crate::waiting::bring(ctx)?;
    if has_brought_words {
        scheduler_role::again_in_turn(ctx, &Op::CarryOn);
        return Ok(());
    }
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
