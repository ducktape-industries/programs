//! What other programs of the network ask huddle by a trait: to hear of what happened at an address it
//! subscribed to, and what it tells people reads as.
use ::program::{Error, ExecCtx, QueryCtx};
use notifier_trait::{Change, Drawn};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Huddle;

impl Subscriber for Huddle {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::heard::announced(ctx, activity, crate::seconds(&ctx.env()))
    }
}

impl notifier_trait::Notifier for Huddle {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }
}
