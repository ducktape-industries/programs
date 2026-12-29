//! What the other programs of the network do through the `notifications` trait: say whom their
//! objects concern now, and ask whom one stood reported to concern. A program that reports is asked what its notices read as, and what stands for
//! an account at a glance, by the `notifier` trait.
use ::program::{Error, ExecCtx, QueryCtx};
use notifications_trait::{Relation, Report};
use notifier_trait::{Object, Source};

use crate::program::Attribution;
use crate::rules::{self, Reported};
use crate::state::{ASKS, NOTIFIERS, PANELS, WORDS};

impl notifications_trait::Notifications for Attribution {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error> {
        asked_by_the_trait(ctx)?;
        rules::report(ctx, reports.into_iter().map(Reported::from).collect())
    }

    fn concerned(ctx: &QueryCtx, object: Object) -> Result<Vec<Relation>, Error> {
        let program = ctx.env().sending_program()?;
        let held = rules::relations(ctx, &Source { program, object })?;
        Ok(held.map(|held| held.relations).unwrap_or_default())
    }
}

fn asked_by_the_trait(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if !NOTIFIERS.has(ctx, &program) {
        NOTIFIERS.insert(ctx, &program);
        WORDS.remove(ctx, &program);
        PANELS.remove(ctx, &program);
        ASKS.remove(ctx, &program);
    }
    rules::still_registered(ctx, &program).map(drop)
}
