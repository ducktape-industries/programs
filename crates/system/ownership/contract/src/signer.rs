//! What a refusal says to whoever needs a party's signature: whom to ask for it, or that nobody can
//! be asked and why.
use crate::Party;
use ::program::{Error, QueryCtx};
use identity_contract::AsksAccount as _;

pub fn asked_to_sign(ctx: &QueryCtx, party: &Party, what: &str) -> Result<String, Error> {
    let signer = match party {
        Party::Account(number) => {
            return ctx.ask_account_to_sign(*number, what);
        }
        Party::Group(_) => format!("an account of {party}"),
        Party::Vote => "the validators".to_owned(),
        Party::Program(program) => return Ok(format!("Only {program} itself sends {what}")),
    };
    Ok(ctx.env().ask_to_sign(&signer, what))
}
