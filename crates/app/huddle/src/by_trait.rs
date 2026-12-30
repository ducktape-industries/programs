//! What other programs of the network, and their screens, ask huddle by a trait: to hear of what happened
//! at an address it subscribed to, what it tells people reads as, and the call on at a place.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::Open;
use calls_trait::{Address, Calls, Held};
use notifier_trait::{Change, Drawn};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Huddle;

impl Subscriber for Huddle {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::heard::announced(ctx, activity, crate::seconds(&ctx.env()))
    }
}

impl Calls for Huddle {
    fn at(ctx: &QueryCtx, places: Vec<Address>) -> Result<Vec<Option<Open<Held>>>, Error> {
        let places = places.into_iter();
        places
            .map(|at| Ok(crate::queries::held(ctx, at)?.as_ref().map(Open::of)))
            .collect()
    }
}

impl notifier_trait::Notifier for Huddle {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::told::words(ctx, change)?.map(Drawn::from))
    }
}
