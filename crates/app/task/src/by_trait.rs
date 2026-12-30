//! What other programs of the network ask task by a trait: of its tasks, who reads and posts on
//! each, what each is called, how an account takes one away and which take in what is said
//! elsewhere; to hear of what happened at an address it subscribed to, what it tells people reads
//! as, whether a task is one account's alone, which may then keep it for itself, and which ops are their
//! sender's own words.
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use abi::open::Open;
use ahead_trait::Ahead;
use notifier_trait::{Panel, PanelRow, PanelsFor};
use resource_trait::{
    Access, Address, Between, Described, Linking, Removal, Resource, Resources, To, What,
};
use subscriber_trait::{Announcement, Subscriber};

use crate::program::Task;
use crate::{Op, PageRequest, PageRows};

impl Subscriber for Task {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        crate::heard::announced(ctx, activity)
    }
}

impl Ahead for Task {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        matches!(op, Op::Answer { .. })
    }
}

impl notifier_trait::Notifier for Task {
    fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
        crate::panels::panels(ctx, of)
    }

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        crate::panels::asks(ctx, of)
    }
}

impl personal_trait::Personal for Task {
    fn is_alone(ctx: &QueryCtx, resource: &str, account: AccountNumber) -> Result<bool, Error> {
        crate::kept::is_alone(ctx, resource, account)
    }

    fn kept(ctx: &ExecCtx, resource: &str, owner: Option<AccountNumber>) -> Result<(), Error> {
        crate::kept::kept_for(ctx, resource, owner)
    }
}

impl Resources for Task {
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

    fn links(
        ctx: &QueryCtx,
        at: &Address,
        between: &[Between],
        page: &PageRequest,
    ) -> Result<PageRows<Open<Linking>>, Error> {
        crate::said::linking(ctx, at, between, page)
    }

    fn taken_in(ctx: &QueryCtx, at: &[Address]) -> Result<Vec<(Address, Resource)>, Error> {
        crate::heard::taken_in(ctx, at)
    }
}
