//! Which account a program acts as, and whether a run is the program's own message to itself.
use program::{AccountNumber, Error, Origin, Principal, ProgramId, QueryCtx, unexpected_reply};

use crate::{Query, Reply};

pub fn account_of(ctx: &QueryCtx, program: &ProgramId) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(account) => Ok(account),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}

pub fn by_itself(ctx: &QueryCtx) -> Result<bool, Error> {
    let env = ctx.env();
    let from_itself = matches!(&env.origin, Origin::Program(program) if *program == env.program);
    if !from_itself {
        return Ok(false);
    }
    let own = account_of(ctx, &env.program)?;
    let as_itself = matches!(env.sender, Some(Principal::Account(number)) if Some(number) == own);
    Ok(as_itself)
}
