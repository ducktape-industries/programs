//! What the other programs of the network ask secrets by a trait: the words of the notices it reports,
//! and to hear what identity announces.
use std::future::{Future, ready};

use ::program::{Ctx, Error, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Secrets;

impl Notifier for Secrets {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::noticed::words(ctx, change)?.map(Drawn::from))
    }
}

impl Subscriber for Secrets {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(crate::waiting::announced(ctx, &activity))
    }
}
