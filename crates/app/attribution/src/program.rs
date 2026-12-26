//! The program: every op and every query, each handed to its rule. A program that refuses a
//! change handed to it is absorbed, so it never fails the write that reported the change.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::rules::{
    change_at, changes, changes_of, changes_to, changes_to_after, head, index, index_notices,
    live_notices, live_to, notice, notices, read, reads, received, received_by, register,
    registered, relations, report, standing,
};
use crate::words::{ask_at, told, worded};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Attribution;

impl Program for Attribution {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[notifications_contract::ROLE];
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

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        crate::upgrade::carry_on(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Register { deliver } => register(ctx, deliver),
            Op::Migrate { .. } => store::Renamed::migrate(),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Index { limit } => index(ctx, limit),
            Op::Report(reported) => report(ctx, vec![reported]),
            Op::ReportBatch { reports } => report(ctx, reports),
            Op::IndexNotices { limit } => index_notices(ctx, limit),
            Op::Received { through } => received(ctx, through),
            Op::ReportWorded { report: told, ask } => {
                ask_at(ctx, ask, false)?;
                report(ctx, vec![told])
            }
            Op::ReportDrawn { report: told, ask } => {
                ask_at(ctx, ask, true)?;
                report(ctx, vec![told])
            }
            Op::RegisterPanels { ask } => crate::panels::register(ctx, ask),
            Op::Read { after, reads } => read(ctx, after, reads),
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
            Query::ChangesTo { recipient, page } => {
                Ok(Reply::Changes(changes_to(ctx, recipient, &page)?))
            }
            Query::ChangesOf { source, page } => {
                Ok(Reply::Changes(changes_of(ctx, &source, &page)?))
            }
            Query::Registered => Ok(Reply::Registered(registered(ctx)?)),
            Query::Change { seq } => Ok(Reply::Change(change_at(ctx, seq)?)),
            Query::LiveTo { recipient, page } => {
                Ok(Reply::Changes(live_to(ctx, recipient, &page)?))
            }
            Query::ChangesToAfter {
                recipient,
                after,
                page,
            } => Ok(Reply::Changes(changes_to_after(
                ctx, recipient, after, &page,
            )?)),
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
        }
    }
}
