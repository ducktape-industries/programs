//! What other programs of the network ask push by a trait: to hear of what happened at an address it
//! subscribed to.
use ::program::{Error, ExecCtx};
use subscriber_trait::{Announcement, Subscriber};

use crate::Push;

impl Subscriber for Push {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::heard(ctx, activity)
    }
}
