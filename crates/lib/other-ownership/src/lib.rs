//! A second program in the role `ownership`, for tests: one list holds every rule ever said, and a rule
//! never changes, so an item whose owner lets somebody else write it links to another. It has no groups but
//! the one that owns the network, and shares nothing with the ownership program but the role.
mod answers;
mod deeds;
mod rules;
#[cfg(test)]
mod tests;

use abi::{AccountNumber, kernel};
use ownership_role::{Op, Query, Reply};
use program::tools::Tools;
use program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

pub struct Deeds;

impl Program for Deeds {
    const NAME: &'static str = "deeds";
    const FILLS: &'static [&'static str] = &[abi::role::OWNERSHIP];
    const ASKS: program::implements::Traits = program::asks!();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Deeds: followed_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = deeds::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    /// Founded with the accounts that own the network, where it is said.
    fn init(ctx: &ExecCtx, owners: &[u8]) -> Result<(), Error> {
        let owners: Vec<AccountNumber> = match owners {
            [] => Vec::new(),
            said => program::decoded(Self::NAME, "the accounts that own the network", said)?,
        };
        deeds::OWNERS.put(ctx, &owners);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Transfer { program, key, to } => rules::transfer(ctx, (program, key), to),
            Op::Record { items } => rules::record(ctx, items),
            Op::LetWrite {
                program,
                key,
                name,
                to,
                like: _,
            } => rules::let_write(ctx, (program, key), &name, to),
        }
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        deeds::renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Ownership(kernel::ownership::Ask::Guard(guard)) => {
                rules::guard(ctx, guard)
            }
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        answers::answer(ctx, query)
    }
}
