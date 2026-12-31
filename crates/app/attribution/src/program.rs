//! The program: every op and every query, each handed to its rule. A program that refuses a
//! change handed to it is absorbed, so it never fails the write that reported the change.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::alerts::{alert_me_of, alerts, keep_quiet, tellers};
use crate::rules::{
    Reported, change_at, changes, changes_of, head, live_notices, notice, notices, read, reads,
    received, received_by, register, registered, relations, report, standing,
};
use crate::state::{ASKS, PANELS};
use crate::words::{ask_at, told, told_since, worded};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Attribution;

impl Program for Attribution {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Attribution: notifications_trait, followed_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Register { deliver } => register(ctx, deliver),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Report(reported) => report(ctx, vec![reported.into()]),
            Op::ReportBatch { reports } => {
                report(ctx, reports.into_iter().map(Reported::from).collect())
            }
            Op::Received { through } => received(ctx, through),
            Op::ReportWorded { report: told, ask } => {
                ask_at(ctx, ask, false)?;
                report(ctx, vec![told.into()])
            }
            Op::ReportDrawn { report: told, ask } => {
                ask_at(ctx, ask, true)?;
                report(ctx, vec![told.into()])
            }
            Op::RegisterPanels { ask } => crate::panels::register(ctx, PANELS, ask),
            Op::RegisterAsks { ask } => crate::panels::register(ctx, ASKS, ask),
            Op::Read { after, reads } => read(ctx, after, reads),
            Op::AlertMeOf { program, reasons } => alert_me_of(ctx, &program, reasons),
            Op::KeepQuiet { program, quiet } => keep_quiet(ctx, &program, quiet),
        }
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::rules::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Relations { source } => Ok(Reply::Relations(relations(ctx, &source)?)),
            Query::Changes { page } => Ok(Reply::Changes(changes(ctx, &page)?)),
            Query::ChangesOf { source, page } => {
                Ok(Reply::Changes(changes_of(ctx, &source, &page)?))
            }
            Query::Registered => Ok(Reply::Registered(registered(ctx)?)),
            Query::Change { seq } => Ok(Reply::Change(change_at(ctx, seq)?)),
            Query::Notices {
                recipient,
                after,
                page,
            } => Ok(Reply::Notices(notices(ctx, recipient, after, &page)?)),
            Query::LiveNotices { recipient, page } => {
                Ok(Reply::Notices(live_notices(ctx, recipient, &page)?))
            }
            Query::Notice { seq } => Ok(Reply::Notice(notice(ctx, seq)?)),
            Query::Head => Ok(Reply::Head(head(ctx)?)),
            Query::Received { account } => Ok(Reply::Received(received_by(ctx, account)?)),
            Query::Standing { recipient, seqs } => {
                Ok(Reply::Standing(standing(ctx, recipient, seqs)?))
            }
            Query::Worded { seq } => Ok(Reply::Worded(worded(ctx, seq)?.map(Box::new))),
            Query::Reads {
                account,
                after,
                page,
            } => Ok(Reply::Reads(reads(ctx, account, after, &page)?)),
            Query::Told { seq } => Ok(Reply::Told(told(ctx, seq)?)),
            Query::Panels { of } => Ok(Reply::Panels(crate::panels::panels(ctx, of)?)),
            Query::Alerts { account, page } => Ok(Reply::Alerts(alerts(ctx, account, &page)?)),
            Query::Tellers { account, page } => Ok(Reply::Tellers(tellers(ctx, account, &page)?)),
            Query::Asks { of } => Ok(Reply::Asks(crate::panels::asks(ctx, of)?)),
            Query::ToldSince {
                recipient,
                after,
                limit,
            } => Ok(Reply::ToldSince(told_since(ctx, recipient, after, limit)?)),
        }
    }
}
