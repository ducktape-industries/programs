//! What compute does for the other programs of its network: the `runner` trait, by which they have a
//! command run, and the `pending` trait, by which they wait for a run again or stop it.
use std::future::Future;

use ::program::{Ctx, Error};
use halo_queue::Delivery;
use pending_trait::Pending;
use runner_trait::Runner;

use crate::{Compute, Run, Want, acting, asked, asker, cancel};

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
