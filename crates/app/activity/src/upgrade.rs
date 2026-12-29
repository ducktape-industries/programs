//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{
    ACTED, COUNTED, COUNTED_FROM, DAYS, LISTED, NAMES, NOTED, SENT_TO, count_days_page,
    count_under_first_ids_page, list_under_first_ids_page, note_sent_to_page,
};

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
    Move::new("counts under first ids", |ctx, after| {
        count_under_first_ids_page(ctx, after, 2_000)
    })
    .into(&[NAMES.table()]),
    Move::new("frames by program", |ctx, _| {
        Ok(moves::more(!note_sent_to_page(ctx, 2_000)?))
    })
    .whole_at(NOTED.table(), |ctx| NOTED.begun(ctx))
    .into(&[SENT_TO.table(), SENT_TO.packs_table()]),
    Move::new("frames by program under first ids", |ctx, after| {
        list_under_first_ids_page(ctx, moves::row(after), 2_000)
    })
    .whole_at(LISTED.table(), |ctx| LISTED.put(ctx, &())),
    Move::new(ACTED.walk(), |ctx, after| ACTED.bring(ctx, after)).into(&[ACTED.packs_table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
