//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::finding::{self, NOTED};
use crate::levels::into_one_order_page;
use crate::over;
use crate::part_of::put_under_the_thing_page;
use crate::rules::note_kept_by_page;
use crate::state::{BY_NAME, ENDED, KEPT_BY, LEVELS, OVER, PUT_AWAY, TAKEN, TAKEN_FROM};

const ARRIVALS: &[&str] = &["a/", "arrived", "r/"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("folders and entries in one order", |ctx, after| {
        into_one_order_page(ctx, moves::row(after), 100)
    })
    .out_of(&[LEVELS.prefix()]),
    Move::new("arrivals let go", |ctx, after| {
        Ok(moves::clear(ctx, ARRIVALS, after, 200))
    })
    .out_of(ARRIVALS),
    Move::new("kept folders by owner", |ctx, after| {
        note_kept_by_page(ctx, moves::row(after), 100)
    })
    .into(&[KEPT_BY.table()])
    .clearing(&[
        KEPT_BY.table(),
        ENDED.table(),
        TAKEN.table(),
        TAKEN_FROM.table(),
    ]),
    Move::new("folders by the words of their name", |ctx, _| {
        Ok(moves::more(!finding::note_page(ctx, 50)?))
    })
    .whole_at(NOTED.table(), |ctx| NOTED.begun(ctx))
    .refilling(&[BY_NAME.table()]),
    Move::new("what is over put away", |ctx, after| {
        over::ask_page(ctx, moves::row(after), 30)
    })
    .refilling(&[OVER.table(), PUT_AWAY.table()]),
    Move::new("what is over put away with all under it", |ctx, after| {
        over::put_away_page(ctx, moves::row(after), 100)
    }),
    Move::new(
        "what sat under a part of a thing put under the thing",
        |ctx, after| put_under_the_thing_page(ctx, moves::row(after), 100),
    ),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
