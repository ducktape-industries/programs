//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::state::{AHEAD, GIVEN, HEADS, NOTED, Noted, QUEUED, QUEUES, TURNS};
use crate::{Op, queues};

pub(crate) const MOVES: &[Move] = &[
    Move::new("index of programs named let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named/"], after, 200))
    })
    .out_of(&["named/"]),
    Move::new("walk of that index let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-walk"], after, 200))
    })
    .out_of(&["named-walk"]),
    Move::new("runs by who booked them", queues::note_older)
        .whole_at(NOTED.table(), |ctx| NOTED.put(ctx, &Noted::All))
        .refilling(&[
            QUEUED.table(),
            QUEUES.table(),
            HEADS.table(),
            AHEAD.table(),
            TURNS.table(),
            GIVEN.table(),
        ]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
