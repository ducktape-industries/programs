//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{name_lists, note_switches, note_what_they_say};
use crate::tables::{SAYS, SAYS_NOTED, SWITCHED, SWITCHES_NOTED};

pub(crate) const MOVES: &[Move] = &[
    Move::new("policies by the one switched to", |ctx, _| {
        Ok(moves::more(!note_switches(ctx, 200)?))
    })
    .whole_at(SWITCHES_NOTED.table(), |ctx| SWITCHES_NOTED.begun(ctx))
    .refilling(&[SWITCHED.table()]),
    Move::new("index of programs policies name let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-policy/"], after, 200))
    })
    .out_of(&["named-policy/"]),
    Move::new("walk of that index let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-policy-walk"], after, 200))
    })
    .out_of(&["named-policy-walk"]),
    Move::new("index of programs defaults name let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-default/"], after, 200))
    })
    .out_of(&["named-default/"]),
    Move::new("walk of defaults let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-default-walk"], after, 200))
    })
    .out_of(&["named-default-walk"]),
    Move::new("policies by whom they let write", |ctx, _| {
        Ok(moves::more(!note_what_they_say(ctx, 200)?))
    })
    .whole_at(SAYS_NOTED.table(), |ctx| SAYS_NOTED.begun(ctx))
    .refilling(&[SAYS.table()]),
    Move::new("policies of apps' lists named for people", name_lists),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
