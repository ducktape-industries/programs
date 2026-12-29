//! What other programs of the network ask release by a trait: to hear of what happened at an address it
//! subscribed to, and what it tells people reads as.
use ::program::{Error, ExecCtx, QueryCtx};
use notifier_trait::{Change, Drawn};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Release;

impl Subscriber for Release {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::rules::announced(ctx, &activity)
    }
}

impl notifier_trait::Notifier for Release {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::rules::words(ctx, change)?.map(Drawn::from))
    }
}
