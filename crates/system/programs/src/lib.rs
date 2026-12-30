//! The `programs` program: the roster of programs a network runs and the changes scheduled to
//! it, by the validators' vote or by the account that holds a name (`Query::Owner`), whose change
//! lands at least [`NOTICE`] blocks after it is made. What the kernel asks of it: the README.
#[macro_use(say)]
extern crate sentence as _;

mod announced;
mod confirming;
mod held;
mod kept;
mod laid;
mod program;
mod ran;
mod readers;
mod rules;
#[cfg(test)]
mod tests;
mod turns;

use ::program::{Error, QueryCtx, unexpected_reply};
pub use program::Programs;
pub use programs_contract::*;

pub(crate) fn settled(ctx: &QueryCtx, holder: Holder) -> Result<Holder, Error> {
    let Holder::Key(key) = holder else {
        return Ok(holder);
    };
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::FirstAccountOf { key: key.clone() };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(role.clone(), &asked)? {
        identity_contract::Reply::Number(number) => {
            Ok(number.map_or(Holder::Key(key), Holder::Account))
        }
        other => Err(unexpected_reply(&role, "FirstAccountOf", &other)),
    }
}

pub(crate) fn as_handed(ctx: &QueryCtx, holder: Holder) -> Result<Holder, Error> {
    let Holder::Key(key) = holder else {
        return Ok(holder);
    };
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::OfKey { key: key.clone() };
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(role.clone(), &asked)? {
        identity_contract::Reply::Number(number) => {
            Ok(number.map_or(Holder::Key(key), Holder::Account))
        }
        other => Err(unexpected_reply(&role, "OfKey", &other)),
    }
}

sentence::sentences!();
