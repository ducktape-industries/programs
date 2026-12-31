//! A second program in the role `programs`, for tests: one row holds a line for each name and every
//! change ever made, and what runs in a block is worked out from the changes that are due. It lands no
//! two changes as one, and shares nothing with the programs program but the role. Beside the row stands
//! only which call waits for which changes.
mod answers;
mod book;
mod rules;
#[cfg(test)]
mod tests;

use abi::{carrier, kernel};
use program::schema::Table;
use program::tools::Tools;
use program::{Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx, decoded};
use programs_role::{Op, Query, Reply};

pub struct Register;

impl Program for Register {
    const NAME: &'static str = "register";
    const FILLS: &'static [&'static str] = &[abi::role::PROGRAMS];
    const ASKS: program::implements::Traits = program::asks!();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Register: followed_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[
        book::BOOK.table(),
        rules::TOGETHER.left.table(),
        rules::TOGETHER.waited.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        rules::found(ctx, decoded(Self::NAME, "Genesis", params)?);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Cancel { height, program } => rules::cancel(ctx, height, program),
            Op::Own { program, holder } => rules::own(ctx, program, holder),
            Op::ScheduleOver {
                scheduled,
                expected,
            } => rules::schedule_over(ctx, scheduled, expected),
            Op::LetUpdate { account, may } => rules::let_update(ctx, account, may),
            Op::Schedule { blocks, changes } => rules::schedule(ctx, blocks, changes),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Programs(told) => rules::told(ctx, told),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        match read {
            kernel::Read::Programs(read) => Ok(abi::encode(&answers::the_kernel(ctx, read)?)),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Programs(carrier::programs::Act::Prepared { code }) => {
                rules::prepared(ctx, code)
            }
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Programs(_) => Ok(Vec::new()),
            other => Err(program::carrier_unasked(other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answers::whoever_asks(ctx, query)
    }
}
