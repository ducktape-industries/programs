//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, decoded};
use moves::Move;

use crate::rules::{gather_kept, index_published, judge_the_held, tell_no_more};
use crate::state::{COMING, ISSUED, WAITED, Waiting};
use crate::{Op, PROGRAM, PageRequest};

const ROWS: u64 = 100;
pub(crate) const HELD: &str = "held for each other, judged again";

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        limit: Some(ROWS),
    }
}

pub(crate) const MOVES: &[Move] = &[
    Move::new("codes by channel", |ctx, after| {
        index_published(ctx, &page(after))
    })
    .into(&[ISSUED.table()]),
    Move::new("what each channel brings", |ctx, after| {
        gather_kept(ctx, &page(after))
    })
    .refilling(&[COMING.table()]),
    Move::new("notices of what waited", |ctx, after| {
        let taken = moves::take(ctx, &[WAITED], after, ROWS);
        for (_, row) in taken.rows {
            let waiting: Waiting = decoded(PROGRAM, "a row of what waited", &row.value)?;
            tell_no_more(ctx, &waiting)?;
        }
        Ok(taken.next)
    })
    .out_of(&[WAITED]),
    Move::new(HELD, |ctx, _| {
        judge_the_held(ctx)?;
        Ok(None)
    }),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
