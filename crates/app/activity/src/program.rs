//! The program: every frame the kernel tells it of, and every query, each handed to its rule.

use ::program::{Error, ExecCtx, Program, QueryCtx, hook};

use crate::rules::{NAMES, acted, days, keep, sent, sent_at, sent_to, used, used_by};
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

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::CarryOn => crate::upgrade::carry_on(ctx),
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
            Query::Acted { account, page } => Reply::Frames(acted(ctx, account, &page)?),
            Query::Sent { account, page } => Reply::Sent(sent(ctx, account, &page)?),
            Query::SentTo {
                account,
                program,
                page,
            } => Reply::Sent(sent_to(ctx, account, &program, &page)?),
            Query::SentAt {
                account,
                height,
                position,
            } => Reply::SentAt(sent_at(ctx, account, height, position)?),
            Query::Used { page } => Reply::Used(used(ctx, &page)?),
            Query::UsedBy { accounts } => Reply::UsedBy(used_by(ctx, &accounts)?),
            Query::Days { account, page } => Reply::Days(days(ctx, account, &page)?),
        })
    }
}
