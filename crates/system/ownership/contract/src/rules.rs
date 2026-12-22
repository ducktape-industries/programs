use crate::Party;
use ::program::{AccountNumber, Error, QueryCtx};
use identity_contract::account_of;

pub fn acting_account(ctx: &QueryCtx, actor: &Party) -> Result<Option<AccountNumber>, Error> {
    match actor {
        Party::Account(number) => Ok(Some(*number)),
        Party::Program(program) => account_of(ctx, program),
        Party::Group(_) | Party::Vote => Ok(None),
    }
}
