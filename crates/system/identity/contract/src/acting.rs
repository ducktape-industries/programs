//! Which account a program acts as, whether a run is the program's own message to itself, for which
//! accounts nobody can be asked to sign, and how a refusal names the account it sends one to.
use program::{AccountNumber, Error, Origin, Principal, ProgramId, QueryCtx, unexpected_reply};

use crate::{Category, Kind, Query, Reply};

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

pub fn name_and_number(name: &str, number: AccountNumber) -> String {
    let numbered = format!("account {number}");
    match name.is_empty() || name == numbered {
        true => numbered,
        false => format!("{name} ({numbered})"),
    }
}

pub fn nobody_signs_for(number: AccountNumber, kind: &Kind) -> Option<String> {
    let why = match kind {
        Kind::User
        | Kind::Program {
            category: Category::Agent | Category::Other(_),
            ..
        } => return None,
        Kind::Program {
            category: Category::Resource,
            ..
        } => {
            "it is a resource's, and only the program that keeps the resource acts as it".to_owned()
        }
        Kind::Program {
            category: Category::Computer,
            ..
        } => "it is a computer's, and only that computer acts as it".to_owned(),
        Kind::System(program) => format!("it is the program {program}'s own"),
        Kind::Foreign { .. } => "it is an account of another network".to_owned(),
    };
    Some(format!("Nobody signs for account {number} here: {why}"))
}

#[test]
fn an_account_is_named_with_its_number_and_by_the_number_alone_where_it_has_no_name() {
    assert_eq!(name_and_number("Dana", 1), "Dana (account 1)");
    assert_eq!(name_and_number("", 1), "account 1");
    assert_eq!(name_and_number("account 1", 1), "account 1");
}
