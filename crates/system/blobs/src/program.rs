//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{bundle, held, index, put, receipt, release, taken};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Blobs;

impl Program for Blobs {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = crate::rules::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, _from: abi::BlobId) -> Result<(), Error> {
        crate::upgrade::carry_on(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Put { blobs } => put(ctx, blobs),
            Op::Receipt { bundle } => receipt(ctx, bundle),
            Op::Taken { blobs } => taken(ctx, blobs),
            Op::Release { from, to, kind } => release(ctx, from, to, kind),
            Op::Index { limit } => index(ctx, limit),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Held { blob } => Reply::Held(held(ctx, blob)?),
            Query::Bundle { n } => Reply::Bundle(bundle(ctx, n)?),
        })
    }
}
