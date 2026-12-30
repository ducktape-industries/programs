//! What compute does for the other programs of its network: the `runner` trait, by which they have a
//! command run, the `pending` trait, by which one asks a run for whoever wrote its op and is answered
//! how it ended, waits for a run again or stops it, and the `placed` trait, by which halo tells it of a
//! computer that takes less of its work.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use halo_queue::Delivery;
use pending_trait::Pending;
use placed_trait::Placed;
use runner_trait::Runner;

use crate::{Compute, Op, Run, Want, acting, asked, asker, cancel, lost};

impl Runner for Compute {
    fn run(ctx: &Ctx, run: runner_trait::Run) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let asked_for = Run {
                account: asker(&ctx)?,
                body: run.job,
                want: Want { labels: run.labels },
                every: 0,
                keep: run.keep,
            };
            let delivery = Delivery::Events {
                deliver: run.deliver,
            };
            asked(&ctx, asked_for, delivery, None, None).await
        }
    }
}

impl Pending for Compute {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Some(Op::Run {
                body,
                want,
                every,
                keep,
                wait,
                unclaimed,
                ..
            }) = answered_by_its_end(&op)
            else {
                return Err(invalid("a name is given to a run whose deliver is empty"));
            };
            let run = Run {
                account: asker(&ctx)?,
                body,
                want,
                every,
                keep,
            };
            asked(&ctx, run, Delivery::Named { name }, wait, unclaimed).await
        }
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(answered_by_its_end(op).is_some())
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
            let run = halo_queue::open_call(&ctx, &delivery)?;
            acting(&ctx, vec![run], cancel(&ctx, run)).await
        }
    }
}

impl Placed for Compute {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

fn answered_by_its_end(op: &[u8]) -> Option<Op> {
    let op = abi::decode(op).ok()?;
    matches!(&op, Op::Run { deliver, .. } if deliver.is_empty()).then_some(op)
}
