//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{SWITCHED, SWITCHES_NOTED, note_switches};

pub(crate) const MOVES: &[Move] = &[
    Move::new("policies by the one switched to", |ctx, _| {
        Ok(moves::more(!note_switches(ctx, 200)?))
    })
    .whole_at(SWITCHES_NOTED.table())
    .refilling(&[SWITCHED.table()]),
    Move::new("index of programs policies name let go", |ctx, _| {
        Ok(moves::clear(ctx, "named-policy/", 200))
    })
    .out_of(&["named-policy/"]),
    Move::new("walk of that index let go", |ctx, _| {
        Ok(moves::clear(ctx, "named-policy-walk", 200))
    })
    .out_of(&["named-policy-walk"]),
    Move::new("index of programs defaults name let go", |ctx, _| {
        Ok(moves::clear(ctx, "named-default/", 200))
    })
    .out_of(&["named-default/"]),
    Move::new("walk of defaults let go", |ctx, _| {
        Ok(moves::clear(ctx, "named-default-walk", 200))
    })
    .out_of(&["named-default-walk"]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
