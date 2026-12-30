//! What the other programs of the network and its screens do through the `notifications` trait: say whom
//! their objects concern now, and read what an account was told. A program that reports is asked what its
//! notices read as, and what stands for an account at a glance, by the `notifier` trait.
use ::program::implements::Called;
use ::program::{Error, ExecCtx, Program as _, ProgramId, QueryCtx};
use abi::open::Open;
use notifications_trait::{KeptRead, PageRequest, PageRows, Relation, Report, ToCarry, ToldPage};
use notifier_trait::{Object, PanelRow, PanelsFor, Source};

use crate::Op;
use crate::program::Attribution;
use crate::rules::{self, Reported};
use crate::state::{ASKS, NOTIFIERS, PANELS, RECEIVED_ON, WORDS};
use crate::words;

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use notifications_trait::Op as Asked;
    let op = match Called::opened::<Asked, Asked>(op)? {
        Asked::Received { through } => Op::Received { through },
        report @ Asked::Report { .. } => return Some(describe::of(&report)),
    };
    Some(crate::describe(&op))
}

impl notifications_trait::Notifications for Attribution {
    fn report(ctx: &ExecCtx, reports: Vec<Report>) -> Result<(), Error> {
        asked_by_the_trait(ctx)?;
        rules::report(ctx, reports.into_iter().map(Reported::from).collect())
    }

    fn received(ctx: &ExecCtx, through: u64) -> Result<(), Error> {
        Attribution::execute(ctx, Op::Received { through })
    }

    fn concerned(ctx: &QueryCtx, object: Object) -> Result<Vec<Relation>, Error> {
        let program = ctx.env().sending_program()?;
        let held = rules::relations(ctx, &Source { program, object })?;
        Ok(held.map(|held| held.relations).unwrap_or_default())
    }

    fn told(
        ctx: &QueryCtx,
        account: u64,
        after: Option<u64>,
        limit: Option<u64>,
    ) -> Result<ToldPage, Error> {
        let page = match after {
            Some(after) => words::told_since(ctx, account, after, limit)?,
            None => words::standing(ctx, account, limit)?,
        };
        let crate::ToldPage {
            height,
            items,
            through,
            more,
        } = page;
        Ok(ToldPage {
            height,
            items,
            through,
            more,
            received: rules::received_by(ctx, account)?,
            received_on: RECEIVED_ON.get(ctx, &account)?,
        })
    }

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<(ProgramId, Open<PanelRow>)>, Error> {
        crate::panels::asks(ctx, of)
    }

    fn reads(
        ctx: &QueryCtx,
        account: u64,
        after: u64,
        page: &PageRequest,
    ) -> Result<PageRows<KeptRead>, Error> {
        Ok(rules::reads(ctx, account, after, page)?.into())
    }

    fn to_carry(ctx: &QueryCtx, after: u64, limit: u64) -> Result<ToCarry, Error> {
        crate::carried::to_carry(ctx, after, limit)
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
