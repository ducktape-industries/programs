//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::computers::settled_page;
use crate::devices::count_the_departed;
use crate::finding::{AMONG, BY_NAME, LISTED, NAMED, RUN_BY, list_page, name_page};
use crate::invites::{BY_KEY_ALONE, UNUSED, listed_by_end};
use crate::rules::pictures_held;
use crate::stand_ins::lend_those_brought;

const REMOVED: [&str; 2] = ["removed/", "removed-head"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("accounts by name, runner and sort", |ctx, _| {
        Ok(moves::more(!list_page(ctx, 100)?))
    })
    .whole_at(LISTED.table(), |ctx| LISTED.begun(ctx))
    .refilling(&[RUN_BY.table(), AMONG.pairs_table(), AMONG.counts_table()]),
    Move::new(
        "accounts by every part of what they are called",
        |ctx, _| Ok(moves::more(!name_page(ctx, 50)?)),
    )
    .whole_at(NAMED.table(), |ctx| NAMED.begun(ctx))
    .refilling(&[BY_NAME.table()]),
    Move::new(
        "mark of accounts by every part of their name let go",
        |ctx, after| Ok(moves::clear(ctx, &["accounts-named"], after, 200)),
    )
    .out_of(&["accounts-named"]),
    Move::new("pictures held", |ctx, after| pictures_held(ctx, after, 100)),
    Move::new("index of programs named let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named/"], after, 200))
    })
    .out_of(&["named/"]),
    Move::new("walk of that index let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-walk"], after, 200))
    })
    .out_of(&["named-walk"]),
    Move::new("log of removed keys let go", |ctx, after| {
        Ok(moves::clear(ctx, &REMOVED, after, 200))
    })
    .out_of(&REMOVED),
    Move::new("computers told from agents", |ctx, after| {
        settled_page(ctx, after, 50)
    }),
    Move::new("faces the code brings lent", lend_those_brought),
    Move::new(
        "keys gone counted from the departures before",
        |ctx, after| count_the_departed(ctx, after, 500),
    )
    .part_of_landing(),
    Move::new("invites by when they end", |ctx, after| {
        listed_by_end(ctx, after, 50)
    })
    .refilling(&[UNUSED.table()]),
    Move::new("invites by their key alone let go", |ctx, after| {
        Ok(moves::clear(ctx, &[BY_KEY_ALONE], after, 200))
    })
    .out_of(&[BY_KEY_ALONE]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
