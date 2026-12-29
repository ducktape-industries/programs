//! What forge-sync hears through the `subscriber` trait: that a link it asked or was asked over
//! closed, so what waits on that network ends.
use std::future::{Future, ready};

use ::program::{Ctx, Error, ExecCtx};
use subscriber_trait::Announcement;

use crate::program::ForgeSync;
use crate::rules;

impl subscriber_trait::Subscriber for ForgeSync {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(heard(ctx, activity))
    }
}

fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    if activity.kind != crosspond_trait::CLOSED_KIND {
        return Ok(());
    }
    let link = crosspond_trait::closed(&activity.event)?;
    for address in activity.addresses {
        subscriptions_trait::unsubscribe(ctx, address);
    }
    rules::closed(ctx, link)
}
