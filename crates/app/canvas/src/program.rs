//! The program: every op and every query, each handed to its rule.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::rules::{clock, push, since};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Canvas;

impl Program for Canvas {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.sender()?;
        match op {
            Op::Push { room, diff } => push(ctx, room, diff),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Since { room, after } => Reply::Entries(since(ctx, room, after)?),
            Query::Clock { room } => Reply::Clock(clock(ctx, room)?),
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Canvas);
