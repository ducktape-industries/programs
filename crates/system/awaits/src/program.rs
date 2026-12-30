//! The program: every op and every query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::kernel;

use crate::held;
use crate::rules::{NAMES, close, owed, park, resolve, stopped, ticket};
use crate::{Op, Open, PROGRAM, Query, Reply};

pub struct Awaits;

impl Program for Awaits {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::AWAITS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const ENDS: &'static str = crate::tools::ENDS;
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Resolve { ticket, answer } => resolve(ctx, ticket, answer),
            Op::Stopped { program } => stopped(ctx, program),
            Op::Hold { call, to } => held::hold(ctx, call, to),
            Op::Later {
                ticket,
                work,
                about,
            } => held::later(ctx, ticket, work, about),
            Op::End { work, outcome } => held::end(ctx, work, outcome),
            Op::Bring { end, after } => held::bring(ctx, end, after),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        let refused = match outcome {
            Outcome::Applied { .. } => None,
            Outcome::Rejected(refusal) => Some(::program::kernel::refusal_from(refusal.clone())),
        };
        held::took(ctx, id, refused.as_ref())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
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
            Query::Held { ticket } => Reply::Held(held::held(ctx, ticket)?),
            Query::HeldFrom {
                target,
                after,
                limit,
            } => Reply::HeldList(held::held_from(ctx, target, after, limit)?),
            Query::Holders {
                ticket,
                after,
                limit,
            } => Reply::Holders(held::holders(ctx, ticket, after, limit)?),
            Query::Waited { target, work } => Reply::Waited(held::waited(ctx, target, work)?),
            Query::Waiting { on } => {
                let call = held::waiting(ctx, on)?;
                Reply::Waiting(call.map(|call| Open::of(&call)))
            }
        })
    }
}
