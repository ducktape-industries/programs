//! The program: it registers with actions in `init`, then asks compute for each check's run and
//! hears its events.
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, Reply as Wanted, decoded};

use crate::rules::{
    ON_A_MACHINE, PODS, PROGRESS, RUNS, heard, migrate, offered, register, run, sweep,
};
use crate::{Config, Op, PROGRAM, PodView, Query, Reply, RunView};

pub struct ActionsPods;

impl Program for ActionsPods {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        let config: Config = decoded(PROGRAM, "Config", params)?;
        let register = actions_contract::Op::Register {
            labels: config.registered(),
            deliver: crate::offered_as(),
        };
        ctx.emit(actions_contract::PROGRAM, &register, Wanted::None);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Run { check } => {
                let held = PODS.get(ctx, &check)?.is_some();
                let on_a_machine = ON_A_MACHINE.get(ctx, &check)?;
                let row = RUNS.get(ctx, &check)?;
                Ok(Reply::Run(
                    row.map(|row| RunView::of(row, held, on_a_machine)),
                ))
            }
            Query::Pods { page } => {
                let pods = PODS.range(ctx, &page)?.try_map(|(check, row)| {
                    let on_a_machine = ON_A_MACHINE.get(ctx, &check)?;
                    Ok((check, PodView::of(row, on_a_machine)))
                })?;
                Ok(Reply::Pods(pods))
            }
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
