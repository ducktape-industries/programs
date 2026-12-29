//! What the other programs of the network ask promises by a trait: of a promise as a thing people talk
//! about, and to hear what was announced where one is measured.
use std::future::{Future, ready};

use ::program::{Ctx, Error, QueryCtx};
use resource_trait::{Access, Described, Resources, What};
use subscriber_trait::{Announcement, Subscriber};

use crate::{Promises, discussed, hearing};

impl Resources for Promises {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        discussed::access(ctx, kind, id)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        discussed::describe(ctx, what)
    }
}

impl Subscriber for Promises {
    fn heard(
        ctx: &Ctx,
        activity: Announcement,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        ready(hearing::announced(ctx, activity))
    }
}
