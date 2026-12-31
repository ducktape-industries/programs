//! What the other programs of the network ask calendar by a trait: of one time of an event as a thing people
//! talk about, to hear what was said there and what came to an end elsewhere, in which words its notices are,
//! and on which days a thing of theirs stands.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use abi::open::Open;
use notifier_trait::{Change, Drawn, PanelRow, PanelsFor};
use resource_trait::{Access, Described, Resources, What};
use written_trait::Written;

use crate::program::Calendar;
use crate::{TIME, ended, notices, on, talked};

impl Resources for Calendar {
    fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
        talked::access(ctx, kind, id)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        talked::describe(ctx, what)
    }
}

impl written_trait::Hearer for Calendar {
    fn hears(_: &QueryCtx, kind: &str, _: &str) -> Result<bool, Error> {
        Ok(kind == TIME)
    }

    fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
        talked::written(ctx, written)
    }
}

impl subscriber_trait::Subscriber for Calendar {
    fn heard(ctx: &ExecCtx, activity: subscriber_trait::Announcement) -> Result<(), Error> {
        ended::heard(ctx, &activity)
    }
}

impl notifier_trait::Notifier for Calendar {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        notices::words(ctx, change)
    }

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        notices::asks(ctx, of)
    }
}

impl calendar_trait::Calendar for Calendar {
    fn on(
        ctx: &QueryCtx,
        things: Vec<String>,
        reader: Option<AccountNumber>,
    ) -> Result<Vec<Open<calendar_trait::Days>>, Error> {
        on::answer(ctx, things, reader)
    }
}
