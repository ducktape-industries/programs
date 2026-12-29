//! What the other programs of the network ask secrets by a trait: the words of the notices it reports,
//! and to hear what identity announces.
use ::program::{Error, ExecCtx, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Secrets;

impl Notifier for Secrets {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::noticed::words(ctx, change)?.map(Drawn::from))
    }
}

impl Subscriber for Secrets {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::waiting::announced(ctx, &activity)
    }
}
