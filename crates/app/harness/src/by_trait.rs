//! What other programs of the network ask harness by a trait: to hear of what happened at an address it
//! subscribed to, and to word the notices it reports.
use std::future::Future;

use ::program::{Ctx, Error, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Harness;

impl Subscriber for Harness {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        crate::posted::announced(ctx.clone(), activity)
    }
}

impl Notifier for Harness {
    fn words(_: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        crate::told_managers::words(change)
    }
}
