//! The program: it registers with actions in `init`, then asks compute for each check's run and
//! hears its events.
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, Reply as Wanted, decoded};

use crate::rules::{PODS, PROGRESS, RUNS, heard, migrate, offered, register, run, sweep};
use crate::{Config, Op, PROGRAM, Query, Reply};

pub struct ActionsPods;

impl Program for ActionsPods {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        let config: Config = decoded(PROGRAM, "Config", params)?;
        let register = actions::Op::Register {
            labels: config.registered(),
            deliver: crate::offered_as(),
        };
        ctx.emit(actions::PROGRAM, &register, Wanted::None);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Run { check } => Ok(Reply::Run(RUNS.get(ctx, &check)?)),
            Query::Pods => Ok(Reply::Pods(PODS.all(ctx)?)),
            Query::Progress { check } => Ok(Reply::Progress(PROGRESS.get(ctx, &check)?)),
        }
    }
}

impl Awaiting for ActionsPods {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Offer(offer) => offered(ctx, offer.check).await,
            Op::Run { check } => run(ctx, check).await,
            Op::Heard { check, event } => heard(&ctx, check, event).await,
            Op::Sweep => sweep(ctx).await,
            Op::Register => register(ctx).await,
            Op::Migrate { limit } => migrate(&ctx, limit),
        }
    }
}

#[cfg(feature = "program")]
::program::export_awaiting!(ActionsPods);
