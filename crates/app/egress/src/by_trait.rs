//! What egress does for the other programs of its network: the `egress` trait, by which they send a
//! request to the world outside and learn where a named service is reached, the `pending` trait, by
//! which they wait for one again or stop it, and the `placed` trait, by which halo tells it of a computer
//! that takes less of its work.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use halo_queue::Delivery;
use pending_trait::Pending;
use placed_trait::Placed;

use crate::program::Egress;
use crate::rules::{endpoint, lost, request, withdraw};
use crate::{Op, Request};

impl egress_trait::Egress for Egress {
    fn request(
        ctx: &Ctx,
        asked: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let egress_trait::Request {
                service,
                head,
                body,
                delivery,
            } = asked;
            let sent = Request::Http {
                service,
                head,
                body,
            };
            request(&ctx, sent, delivery, None).await
        }
    }

    fn base(ctx: &QueryCtx, service: &str) -> Result<Option<String>, Error> {
        Ok(endpoint(ctx, service)?.and_then(|endpoint| endpoint.base))
    }
}

impl Pending for Egress {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move {
            let Some((asked, wait)) = answered_whole(&op) else {
                return Err(invalid(
                    "a name is given to a request that is answered whole",
                ));
            };
            request(&ctx, asked, Delivery::Named { name }, wait).await
        }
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
        async move { withdraw(&ctx, delivery).await }
    }
}

impl Placed for Egress {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

fn answered_whole(op: &[u8]) -> Option<(Request, Option<u64>)> {
    match ::program::abi::decode(op) {
        Ok(Op::Request {
            request,
            delivery,
            wait,
        }) if delivery.whole() => Some((request, wait)),
        _ => None,
    }
}
