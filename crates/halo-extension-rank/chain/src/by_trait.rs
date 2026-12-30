//! What rank does for the other programs of its network: the `pending` trait, by which one that sent
//! an ask on for an agent waits for its answer again or stops it, and the `placed` trait, by which halo
//! tells it of a computer that takes less of its work.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use pending_trait::Pending;
use placed_trait::Placed;

use crate::{Delivery, Op, Rank, found, lost, take_back};

impl Pending for Rank {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Some(Op::Find { ask, wait, .. }) = find(&op) else {
                return Err(invalid("a name is given to an ask for a ranking"));
            };
            found(&ctx, ask, Some(name), wait).await
        }
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(find(op).is_some())
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { take_back(&ctx, delivery).await }
    }
}

impl Placed for Rank {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

fn find(op: &[u8]) -> Option<Op> {
    let op = abi::decode(op).ok()?;
    matches!(op, Op::Find { .. }).then_some(op)
}
