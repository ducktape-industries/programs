//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::rules::{self, index_history_page, waits_on_a_vote};
use crate::state::ANSWERED;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

pub(crate) const MOVES: &[Move] = &[Move::new("answers by account", |ctx, after| {
    index_history_page(ctx, &page(after, 50))
})
.refilling(&[ANSWERED.table()])];

/// A request asked of an earlier build waits on a vote whose end that build was told by an op.
fn hear_the_votes(ctx: &ExecCtx) -> Result<(), Error> {
    match waits_on_a_vote(ctx)? {
        true => rules::hear_the_votes(ctx),
        false => Ok(()),
    }
}

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    moves::land(ctx, &[], &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, &[], &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    hear_the_votes(ctx)?;
    notifications_trait::introduce(ctx);
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
