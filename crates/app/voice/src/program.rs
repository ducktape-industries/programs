//! The program: init keeps the service, owner and setup; every op and query goes to `rules.rs`.
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Need, Program, QueryCtx, Resource, decoded};

use crate::rules::{
    self, RINGS, SESSIONS, SETUP, bill, close, decline, expire, open, ring, ringing, set_budget,
    set_setup, spending,
};
use crate::{Config, Op, PROGRAM, Query, Reply};

pub struct Voice;

impl Program for Voice {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        let config: Config = decoded(PROGRAM, "Config", params)?;
        rules::init(ctx, config)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Session { id } => Reply::Session(SESSIONS.get(ctx, &id)?),
            Query::Ring { id } => Reply::Ring(RINGS.get(ctx, &id)?),
            Query::Ringing { account, page } => Reply::Rings(ringing(ctx, account, &page)?),
            Query::Setup => Reply::Setup(SETUP.get(ctx)?.unwrap_or_default()),
            Query::Spending => Reply::Spending(spending(ctx)?),
        })
    }

    fn access(_ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
        Ok(rules::needs(op))
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
        rules::resource(ctx, key)
    }
}

impl Awaiting for Voice {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Open {
                session,
                room,
                with,
                offer,
                answers,
            } => open(ctx, session, room, with, offer, answers).await,
            Op::Close { session } => close(&ctx, session),
            Op::Ring {
                ring: id,
                to,
                room,
                reason,
            } => ring(ctx, id, to, room, reason).await,
            Op::Decline { ring } => decline(&ctx, ring),
            Op::SetSetup { setup } => set_setup(&ctx, setup),
            Op::Expire { ring } => expire(&ctx, ring),
            Op::Bill { session, seconds } => bill(&ctx, session, seconds),
            Op::SetBudget { cents } => set_budget(&ctx, cents),
        }
    }
}

#[cfg(feature = "program")]
::program::export_awaiting!(Voice);
