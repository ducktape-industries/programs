//! What the other programs of the network ask pages by a trait: of its pages and their blocks, and
//! how an account takes one away; the words of the notices it reports; and whether a page is one
//! account's alone, which may then keep it for itself.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use notifier_trait::{Change, Drawn};
use resource_trait::{Access, Described, Removal, Resources, To, What};

use crate::program::Pages;

impl notifier_trait::Notifier for Pages {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::discussed::words(ctx, change)?.map(Drawn::from))
    }
}

impl personal_trait::Personal for Pages {
    fn is_alone(ctx: &QueryCtx, resource: &str, account: AccountNumber) -> Result<bool, Error> {
        crate::kept::is_alone(ctx, resource, account)
    }

    fn kept(ctx: &ExecCtx, resource: &str, owner: Option<AccountNumber>) -> Result<(), Error> {
        crate::kept::kept_for(ctx, resource, owner)
    }
}

impl Resources for Pages {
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
        let mut admitted = Vec::new();
        for one in who {
            let is_let = match to {
                To::Post => crate::discussed::may_post(ctx, kind, id, &one)?,
                To::TakePart | To::Answer => true,
                To::BeNamed => resource_trait::is_of_this_network(&one),
            };
            if is_let {
                admitted.push(one);
            }
        }
        Ok(admitted)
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
