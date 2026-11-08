//! The program: harness tells it a conversation's frames settled (`Settled`), a graph's jobs run one at a time (`Work`),
//! and the graph is read a node at a time.
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx};

use crate::graph::{DISTILLANTS, EPISODES, LEAVES, STREAM};
use crate::harvest::{ACTIVATED, BUSY, MARK, NEXT, QUEUE, RECEIPTS};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Narrative;

impl Program for Narrative {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = &[
        DISTILLANTS.table(),
        LEAVES.table(),
        EPISODES.table(),
        STREAM.table(),
        ACTIVATED.table(),
        MARK.table(),
        QUEUE.table(),
        NEXT.table(),
        BUSY.table(),
        RECEIPTS.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        crate::harvest::activate(ctx);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Search {
                agent,
                text,
                limit,
                after,
            } => Ok(Reply::Found(crate::read::search(
                ctx, agent, &text, limit, after,
            )?)),
            Query::Open {
                agent,
                id,
                limit,
                after,
            } => Ok(Reply::Opened(crate::read::open(
                ctx, agent, &id, limit, after,
            )?)),
            Query::Receipts { agent, page } => Ok(Reply::Receipts(crate::harvest::receipts(
                ctx, agent, &page,
            )?)),
            Query::Queued { agent, page } => {
                Ok(Reply::Queued(crate::harvest::queued(ctx, agent, &page)?))
            }
        }
    }
}

impl Awaiting for Narrative {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Settled(settled) => crate::harvest::settled(&ctx, settled).await,
            Op::Work { agent } => crate::harvest::work(&ctx, agent).await,
        }
    }
}

#[cfg(feature = "program")]
::program::export_awaiting!(Narrative);
