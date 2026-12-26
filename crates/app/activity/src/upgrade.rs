//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{ACTED, COUNTED, COUNTED_FROM, DAYS, count_days_page};

pub(crate) const MOVES: &[Move] = &[
    Move::new("index of programs named let go", |ctx, after| {
        Ok(moves::clear(ctx, &["n/"], after, 200))
    })
    .out_of(&["n/"]),
    Move::new("walk of that index let go", |ctx, after| {
        Ok(moves::clear(ctx, &["named-walk"], after, 200))
    })
    .out_of(&["named-walk"]),
    Move::new("frames by day", |ctx, _| {
        Ok(moves::more(!count_days_page(ctx, 500)?))
    })
    .whole_at(COUNTED.table(), |ctx| COUNTED.put(ctx, &None))
    .refilling(&[DAYS.table(), COUNTED_FROM.table()]),
    Move::new(ACTED.walk(), |ctx, after| ACTED.bring(ctx, after)).into(&[ACTED.packs_table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
