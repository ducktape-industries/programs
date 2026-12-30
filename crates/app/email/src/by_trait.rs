//! What other programs of the network ask email by a trait: the words of the notices it reports, and what a
//! mailbox is called and who reads it, for whoever keeps its conversation, its policy or its key.
use ::program::{Error, Principal, QueryCtx};
use notifier_trait::{Change, Drawn, Notifier};
use resource_trait::{Access, Described, Resources, To, What};

use crate::program::Email;
use crate::{discussed, notices};

impl Notifier for Email {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        notices::drawn(ctx, change)
    }
}

impl Resources for Email {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        discussed::access(ctx, kind, id)
    }

    fn admits(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _to: To,
        who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        discussed::admits(ctx, kind, id, who)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        discussed::describe(ctx, what)
    }
}
