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
        std::future::ready(crate::cards::announced(ctx, activity))
    }
}
