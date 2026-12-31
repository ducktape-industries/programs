//! The program: every op and every query, each handed to its rule. What a listener refused to hear
//! undoes nothing.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::kernel;

use crate::rules::{
    book, cancel, due, entry, owed, ran, schedule, schedule_at, schedule_told, waiting,
};
use crate::state::NAMES;
use crate::{Op, PROGRAM, Query, Reply, in_turn};

pub struct Scheduler;

impl Program for Scheduler {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::SCHEDULER];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = crate::tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, crate::tools::Queries>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::rules::init(ctx);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.lands_as_one();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Schedule {
                height,
                target,
                payload,
            } => schedule(ctx, height, target, payload).map(drop),
            Op::Cancel { entry: id } => cancel(ctx, id),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::ScheduleAt {
                time,
                target,
                payload,
            } => schedule_at(ctx, time, target, payload).map(drop),
            Op::ScheduleTold {
                when,
                target,
                payload,
                told,
            } => schedule_told(ctx, when, target, payload, told),
            Op::ScheduleInTurn { payload } => in_turn::schedule(ctx, payload),
            Op::Book {
                when,
                target,
                payload,
                told,
            } => book(ctx, when, target, payload, told),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        in_turn::renamed(ctx, from, to)?;
        NAMES.follow(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Scheduler(kernel::scheduler::Ask::Ran { entry: id, receipt }) => {
                ran(ctx, id, receipt)
            }
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let reply = match read {
            kernel::Read::Scheduler(kernel::scheduler::Read::Due {
                height,
                after,
                limit,
            }) => owed(ctx, height, after, limit)?,
            kernel::Read::Scheduler(kernel::scheduler::Read::Entry { id }) => {
                kernel::scheduler::Reply::Entry(entry(ctx, id)?)
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Due {
                height,
                after,
                limit,
            } => due(ctx, height, after, limit),
            Query::Entry { id } => Ok(Reply::Entry(entry(ctx, id)?)),
            Query::Waiting { after, limit } => waiting(ctx, after, limit),
            Query::Line => Ok(Reply::Line(in_turn::line(ctx)?)),
        }
    }
}
