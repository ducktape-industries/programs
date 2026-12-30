//! What other programs of the network ask harness by a trait: to hear of what happened at an address it
//! subscribed to, to word the notices it reports, and to say whether it has had enough of a reply.
use ::program::{Error, ExecCtx, QueryCtx};
use asker_trait::Asker;
use notifier_trait::{Change, Drawn, Notifier};
use pending_trait::Delivery;
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Harness;

impl Subscriber for Harness {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::posted::announced(ctx, activity)
    }
}

impl Notifier for Harness {
    fn words(_: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        crate::told_managers::words(change)
    }
}

impl Asker for Harness {
    fn enough(ctx: &QueryCtx, delivery: Delivery) -> Result<bool, Error> {
        crate::room_for_a_person::had_enough(ctx, &delivery)
    }
}
