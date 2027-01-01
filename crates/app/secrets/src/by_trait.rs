//! What the other programs of the network ask secrets by a trait: the words of the notices it reports,
//! and to hear what identity announces and which computer stopped running it.
use std::future::{Future, ready};

use ::program::{Ctx, Error, ExecCtx, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};
use placed_trait::Placed;
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Secrets;

impl Notifier for Secrets {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::noticed::words(ctx, change)?.map(Drawn::from))
    }
}

/// Nothing of secrets' is a computer's any more: one is told of as the slot of an older version goes.
impl Placed for Secrets {
    fn takes_less(_: &Ctx, _: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(Ok(()))
    }
}

impl Subscriber for Secrets {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::waiting::announced(ctx, &activity)
    }
}
