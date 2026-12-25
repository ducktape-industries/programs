//! The program: every frame the kernel tells it of, and every query, each handed to its rule.

use ::program::{Error, ExecCtx, Program, QueryCtx, hook};

use store::Renamed;

use crate::rules::{NAMES, acted, count_days, days, keep, sent, unkept, used, used_by};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Activity;

impl Program for Activity {
    const NAME: &'static str = PROGRAM;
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

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        crate::upgrade::carry_on(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Migrate { .. } => Renamed::migrate(),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Index { .. } => Renamed::index(ctx),
            Op::CountDays { limit } => count_days(ctx, limit),
        }
    }

    fn hook(ctx: &ExecCtx, record: hook::Record) -> Result<(), Error> {
        keep(ctx, record)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Frames { .. } => return Err(unkept("every frame")),
            Query::Acted { account, page } => Reply::Frames(acted(ctx, account, &page)?),
            Query::Sent { account, page } => Reply::Sent(sent(ctx, account, &page)?),
            Query::Used { page } => Reply::Used(used(ctx, &page)?),
            Query::UsedBy { accounts } => Reply::UsedBy(used_by(ctx, &accounts)?),
            Query::Days { account, page } => Reply::Days(days(ctx, account, &page)?),
        })
    }
}
