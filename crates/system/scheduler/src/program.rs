//! The program: every op and every query, each handed to its rule.

use ::program::schema::{Return, returns};
use ::program::tools::Tools;
use ::program::{EntryId, Error, ExecCtx, Program, QueryCtx};

use crate::rules::{cancel, due, entry, index, migrate, ran, renamed, schedule};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Scheduler;

impl Program for Scheduler {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = &[returns::<EntryId>("Schedule"), returns::<bool>("Index")];

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        crate::rules::init(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Schedule {
                height,
                target,
                payload,
            } => schedule(ctx, height, target, payload),
            Op::Cancel { entry: id } => cancel(ctx, id),
            Op::Ran { entry: id, receipt } => ran(ctx, id, receipt),
            Op::Migrate {
                height,
                first,
                last,
            } => migrate(ctx, height, first, last),
            Op::Index { limit } => index(ctx, limit),
        }
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Due {
                height,
                after,
                limit,
            } => due(ctx, height, after, limit),
            Query::Entry { id } => Ok(Reply::Entry(entry(ctx, id)?)),
        }
    }
}

#[cfg(feature = "program")]
::program::export!(Scheduler);
