//! What other programs of the network ask push by a trait: to hear of what happened at an address it
//! subscribed to.
use std::future::Future;

use ::program::{Ctx, Error};
use subscriber_trait::{Announcement, Subscriber};

use crate::Push;

impl Subscriber for Push {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { crate::heard(&ctx, activity).await }
    }
}
