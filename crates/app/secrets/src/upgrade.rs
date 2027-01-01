//! What an upgrade does before anyone meets the new code: it is refused while a computer still has a
//! value of an earlier version's, and the rows earlier builds kept are brought to what this one reads,
//! a page a run.
use ::program::{Error, ExecCtx, Reply};
use moves::Move;

use crate::waiting::hear_identity;
use crate::{Op, PageRequest, asks, vault};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

/// The lane on which a vault of an earlier version handed its values to the next.
const VAULTS_LANE: &str = "ducktape-industries/secrets/vault";

pub(crate) const ASKS: &[&str] = &[
    approvals_trait::NAME,
    notifications_trait::NAME,
    subscriptions_trait::NAME,
];

pub(crate) const MOVES: &[Move] = &[
    Move::new("offers that let no one read let go", |ctx, after| {
        Ok(moves::clear(ctx, &["o/", "t/"], after, 200))
    })
    .out_of(&["o/", "t/"]),
    Move::new("asks taken away", |ctx, after| {
        asks::let_go_page(ctx, &page(after, 50))
    })
    .out_of(&["k/"]),
    Move::new("what asks were kept by let go", |ctx, after| {
        Ok(moves::clear(ctx, asks::TABLES, after, 200))
    })
    .out_of(asks::TABLES),
    Move::new("the lane between vaults closed", |ctx, _| {
        close_the_lane(ctx).map(|()| None)
    }),
    Move::new("values no vault took ended", |ctx, after| {
        vault::end_awaited(ctx, &page(after, 50))
    })
    .out_of(&["p/"]),
    Move::new("what vaults kept let go", |ctx, after| {
        Ok(moves::clear(ctx, vault::TABLES, after, 200))
    })
    .out_of(vault::TABLES),
    Move::new("slots of vaults given up", |ctx, after| {
        vault::give_up_slots(ctx, after, 50)
    }),
];

/// Where halo lists no such lane it refuses, which comes back to `reply` and undoes nothing.
fn close_the_lane(ctx: &ExecCtx) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let close = halo_contract::Op::Close {
        name: VAULTS_LANE.to_owned(),
    };
    ctx.emit(halo, &close, Reply::Wanted);
    Ok(())
}

pub(crate) fn begins(ctx: &ExecCtx) -> Result<(), Error> {
    ctx.blob_unread(crate::COPY_KIND);
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    hear_identity(ctx)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
