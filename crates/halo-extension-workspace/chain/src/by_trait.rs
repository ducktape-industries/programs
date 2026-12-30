//! What workspace does for the other programs of its network: the `pending` trait, by which one that
//! sent a tool call on for an agent waits for its answer again or stops it.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx, invalid};
use pending_trait::Pending;

use crate::{Delivery, Routing, Workspace, expiring, routed, withdrawn};

impl Pending for Workspace {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        under(ctx.clone(), name, answered_whole(&op))
    }

    fn sent_on(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let alone = answered_whole(&op).map(|whole| Routing {
            carry: None,
            reads: None,
            ..whole
        });
        under(ctx.clone(), name, alone)
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(answered_whole(op).is_some())
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { withdrawn(&ctx, delivery).await }
    }
}

async fn under(ctx: Ctx, name: Vec<u8>, whole: Option<Routing>) -> Result<(), Error> {
    let Some(whole) = whole else {
        return Err(invalid(
            "a name is given to a tool call that is answered whole",
        ));
    };
    let delivery = Delivery::Named { name };
    routed(&ctx, Routing { delivery, ..whole }, expiring).await
}

fn answered_whole(op: &[u8]) -> Option<Routing> {
    let routing = Routing::of(abi::decode(op).ok()?)?;
    routing.delivery.whole().then_some(routing)
}
