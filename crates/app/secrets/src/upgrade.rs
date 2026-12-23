//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::asks::index_choices_page;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const MOVES: &[Move] = &[Move {
    name: "asks as choices",
    page: |ctx, after| index_choices_page(ctx, &page(after, 50)),
}];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::noticed::register(ctx)?;
    carry_on(ctx)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
