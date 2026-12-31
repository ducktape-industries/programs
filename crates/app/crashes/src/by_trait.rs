//! What crashes does for the other programs of its network: the `pending` trait, by which one that sent a
//! read on for an agent waits for its answer again or stops it, and the `placed` trait, by which halo
//! tells it of a computer that keeps its crashes no more.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use halo_queue::Delivery;
use pending_trait::Pending;
use placed_trait::Placed;

use crate::reading::{lost, read};
use crate::{Crashes, Op};

impl Pending for Crashes {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Some((node, from)) = a_read(&op) else {
                return Err(invalid("a name is given to a read"));
            };
            read(&ctx, node, from, Delivery::Named { name }).await
        }
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(a_read(op).is_some())
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let withdrawn = halo_queue::withdraw_delivering(&ctx, &delivery).await;
            withdrawn.map(drop)
        }
    }
}

impl Placed for Crashes {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

fn a_read(op: &[u8]) -> Option<(Vec<u8>, u64)> {
    let op: Op = abi::decode(op).ok()?;
    match op {
        Op::Read { node, from } => Some((node, from)),
        _ => None,
    }
}
