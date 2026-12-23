//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};
use abi::kernel;

use crate::rules::{close, migrate, owed, park, resolve, stopped, ticket};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Awaits;

impl Program for Awaits {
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
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Resolve { ticket, answer } => resolve(ctx, ticket, answer),
            Op::Migrate {
                height,
                first,
                last,
            } => migrate(ctx, height, first, last),
            Op::Stopped { program } => stopped(ctx, program),
        }
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::rules::renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Awaits(kernel::awaits::Ask::Park {
                frame,
                program,
                calls,
            }) => park(ctx, frame, program, calls),
            kernel::Ask::Awaits(kernel::awaits::Ask::Resolve { ticket, answer }) => {
                resolve(ctx, ticket, answer)
            }
            kernel::Ask::Awaits(kernel::awaits::Ask::Close { frame }) => close(ctx, frame),
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        match read {
            kernel::Read::Awaits(kernel::awaits::Read::Ticket { ticket: number }) => Ok(
                abi::encode(&kernel::awaits::Reply::Ticket(ticket(ctx, number)?)),
            ),
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Ticket { ticket: number } => Reply::Ticket(ticket(ctx, number)?),
            Query::Owed {
                target,
                after,
                limit,
            } => Reply::Tickets(owed(ctx, target, after, limit)?),
        })
    }
}
