//! A second program in the role `access`, for tests: one row a program holds every list of its keys, and
//! the list nearest the root decides, so nobody opens below what is closed above. Who reads which program
//! is said as the network is founded. It shares nothing with the access program but the role.
mod lists;
mod rules;
#[cfg(test)]
mod tests;

use abi::{AccountNumber, ProgramId, carrier, kernel};
use access_role::{Letting, Op, Query, Reply};
use program::tools::Tools;
use program::{Error, ExecCtx, Program, QueryCtx};

pub struct Gate;

impl Program for Gate {
    const NAME: &'static str = "gate";
    const FILLS: &'static [&'static str] = &[abi::role::ACCESS];
    const ASKS: program::implements::Traits = program::asks!();
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Gate: followed_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [program::schema::Table] = lists::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    /// Founded with each program that only some read, and those accounts.
    fn init(ctx: &ExecCtx, readers: &[u8]) -> Result<(), Error> {
        let readers: Vec<(ProgramId, Vec<AccountNumber>)> = match readers {
            [] => Vec::new(),
            said => program::decoded(Self::NAME, "who reads each program", said)?,
        };
        for (name, accounts) in readers {
            lists::READERS.put(ctx, &name, &accounts);
        }
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Move { program, from, to } => rules::moved(ctx, program, &from, &to),
            Op::SetList { program, key, to } => match to {
                Letting::Whole(list) => rules::set(ctx, program, key, list),
                Letting::Amended { add, remove } => rules::amend(ctx, program, key, add, &remove),
            },
        }
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        lists::renamed(ctx, from, to)
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Access(kernel::access::Ask::Check {
                program,
                actor,
                needs,
            }) => rules::check(ctx, &program, &actor, &needs),
            other => Err(program::kernel_unasked(&other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        match read {
            carrier::Read::Access(carrier::access::Read::Readable { reader }) => {
                let readable = rules::readable(ctx, reader)?;
                let answer = carrier::access::Answer::Readable(readable);
                Ok(carrier::Answer::Access(answer))
            }
            other => Err(program::carrier_unasked(&other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Writers { program, key } => {
                let resource = |at: &str| ctx.resource(program.clone(), at);
                Reply::Writers(rules::writers(ctx, &program, &key, resource)?)
            }
            Query::Readable { reader } => Reply::Readable(rules::readable(ctx, reader)?),
            Query::JudgeOwn { actor, needs, kept } => {
                Reply::Judged(rules::judged_own(ctx, &actor, &needs, &kept)?)
            }
        })
    }
}
