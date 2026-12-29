//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run, and each owner whose value a vault still keeps is told.
use ::program::{Error, ExecCtx, Reply};
use moves::Move;

use crate::noticed::{self, Why};
use crate::state::SECRETS;
use crate::vault::{looked_at_again, value_left};
use crate::waiting::hear_identity;
use crate::{Op, PageRequest, asks};

fn page(after: Option<Vec<u8>>, limit: u64) -> PageRequest {
    PageRequest {
        after,
        limit: Some(limit),
    }
}

/// The lane on which a vault of an earlier version handed its values to the next.
const VAULTS_LANE: &str = "ducktape-industries/secrets/vault";

pub(crate) const ASKS: &[&str] = &[
    abi::role::APPROVALS,
    notifications_contract::ROLE,
    subscriptions_contract::ROLE,
];

pub(crate) const MOVES: &[Move] = &[
    Move::new("offers that let no one read let go", |ctx, after| {
        Ok(moves::clear(ctx, &["o/", "t/"], after, 200))
    })
    .out_of(&["o/", "t/"]),
    Move::new("values of computers that left let go", |ctx, after| {
        looked_at_again(ctx, &page(after, 50))
    }),
    Move::new("asks taken away", |ctx, after| {
        asks::let_go_page(ctx, &page(after, 50))
    })
    .out_of(&["k/"]),
    Move::new("what asks were kept by let go", |ctx, after| {
        Ok(moves::clear(ctx, asks::TABLES, after, 200))
    })
    .out_of(asks::TABLES),
    Move::new("owners of values in a vault told", |ctx, after| {
        tell_owners(ctx, &page(after, 50))
    }),
    Move::new("the lane between vaults closed", |ctx, _| {
        close_the_lane(ctx).map(|()| None)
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

fn tell_owners(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let secrets = SECRETS.range(ctx, page)?;
    for (name, _) in secrets.items {
        if value_left(ctx, &name)?.is_some() {
            noticed::to_change(ctx, &name, Why::InVault)?;
        }
    }
    Ok(secrets.next)
}

pub(crate) fn begins(ctx: &ExecCtx) -> Result<(), Error> {
    ctx.blob_unread(crate::COPY_KIND);
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    hear_identity(ctx)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
