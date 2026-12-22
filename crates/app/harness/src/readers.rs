//! What an agent reads through its tools: every read of another program a tool makes for the
//! agent goes through `read`, which refuses a program a read list keeps from the agent's account.

use ::program::{AccountNumber, Error, QueryCtx, unauthorized, unexpected_reply};
use borsh::{BorshDeserialize, BorshSerialize};

pub(crate) fn read<T>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: &str,
    read: impl FnOnce(&QueryCtx) -> Result<T, Error>,
) -> Result<T, Error> {
    admitted(ctx, agent, program)?;
    read(ctx)
}

pub(crate) fn query<Q: BorshSerialize, R: BorshDeserialize>(
    ctx: &QueryCtx,
    agent: AccountNumber,
    program: &str,
    query: &Q,
) -> Result<R, Error> {
    let answer = read(ctx, agent, program, |ctx| {
        let asked = crate::reading::asked_as(ctx, agent, program, abi::encode(query))?;
        ctx.query_raw(program.to_owned(), asked)
    })?;
    abi::decode(&answer).map_err(::program::kernel::error_from)
}

fn admitted(ctx: &QueryCtx, agent: AccountNumber, program: &str) -> Result<(), Error> {
    let Some(bound) = ctx.env().roles.get(abi::role::ACCESS).cloned() else {
        return Ok(());
    };
    let asked = access_contract::Query::Readable {
        reader: access_contract::Reader::Account(agent),
    };
    let unread =
        match ctx.query::<access_contract::Query, access_contract::Reply>(&bound, &asked)? {
            access_contract::Reply::Readable(readable) => readable.unread,
            other => return Err(unexpected_reply(&bound, "Readable", &other)),
        };
    let mut kept = false;
    for name in &unread {
        if ctx.same_program(name, program)? {
            kept = true;
            break;
        }
    }
    match kept {
        true => Err(unauthorized(format!(
            "{program} is read only by the readers its read list admits, and account {agent} is not one"
        ))),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests;
