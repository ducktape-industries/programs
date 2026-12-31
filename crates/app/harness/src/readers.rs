//! What an agent reads through its tools: every read of another program a tool makes for the
//! agent goes through `read`, which refuses a program a read list keeps from the agent's account.

use ::program::{AccountNumber, Error, QueryCtx, unauthorized};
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
        let payload = abi::encode(query);
        let asked = match crate::schema::schema_of(ctx, program) {
            Ok(interface) => crate::reading::asked_as(agent, &interface, payload),
            Err(_) => payload,
        };
        ctx.query_raw(program.to_owned(), asked)
    })?;
    abi::decode(&answer).map_err(::program::kernel::error_from)
}

fn admitted(ctx: &QueryCtx, agent: AccountNumber, program: &str) -> Result<(), Error> {
    let reader = access_role::Reader::Account(agent);
    match access_role::kept_from(ctx, reader, program)? {
        true => Err(unauthorized(format!(
            "{program} is read only by the readers its read list admits, and account {agent} is not one"
        ))),
        false => Ok(()),
    }
}

#[cfg(test)]
mod tests;
