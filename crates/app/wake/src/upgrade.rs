//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::rules::subscribe_a_page;
use crate::{Op, PageRequest};

pub(crate) const MOVES: &[Move] = &[Move {
    name: "wakes subscribed",
    page: |ctx, after| {
        let page = PageRequest {
            after,
            limit: Some(100),
        };
        subscribe_a_page(ctx, &page)
    },
}];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
