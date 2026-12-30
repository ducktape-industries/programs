//! What the other programs of the network ask speech by a trait: the words of the notices it reports, and
//! what becomes of its asks as halo tells it of a computer that takes less of its work.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx};
use abi::role::halo::MAX_PAGE;
use notifier_trait::{Change, Drawn};
use placed_trait::Placed;

use crate::program::Speech;
use crate::rules::lost;

impl notifier_trait::Notifier for Speech {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }
}

impl Placed for Speech {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}
