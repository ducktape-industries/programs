//! What other programs of the network ask chat by a trait: of its rooms and how an account takes one
//! away, and to hear of what happened at an address it subscribed to.
use std::future::Future;

use ::program::{AccountNumber, Ctx, Error, Principal, QueryCtx};
use resource_trait::{Access, Described, Removal, Resources, To, What};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Chat;

impl Subscriber for Chat {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(crate::newcomers::announced(ctx, activity))
    }
}

impl Resources for Chat {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        crate::discussed::access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        crate::discussed::admits(ctx, kind, id, to, who)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        crate::discussed::describe(ctx, what)
    }

    fn removal(
        ctx: &QueryCtx,
        tail: &[String],
        by: AccountNumber,
    ) -> Result<Option<Removal>, Error> {
        crate::rules::removal(ctx, tail, by)
    }
}
