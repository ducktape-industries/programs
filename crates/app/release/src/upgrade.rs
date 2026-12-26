//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::rules::index_published;
use crate::state::ISSUED;
use crate::{Op, PageRequest};

pub(crate) const MOVES: &[Move] = &[Move::new("codes by channel", |ctx, after| {
    let page = PageRequest {
        after,
        limit: Some(100),
    };
    index_published(ctx, &page)
})
.into(&[ISSUED.table()])];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
