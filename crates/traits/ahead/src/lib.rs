//! The `ahead` trait: what a program answers before a person is offered to agree ahead to all that one
//! asker asks of them (identity's `AgreeAhead`). Such a yes reaches no op that waits for the person's own
//! signature whoever asked it, and a request that a program made for somebody is that one's. Each is known
//! to the program that enforces it, so it answers here by the same rule it refuses by.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask_of};
use program::{
    AccountNumber, Error, ExecCtx, Program, ProgramId, QueryCtx, abi, code, unexpected_reply,
};

program::within!("ahead", of_an_address);

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// Whether an op of the program asked, sent as `account`, waits for that account's own signature
    /// whatever it agreed to ahead: the program refuses it once somebody else had it sent. Yes for an op
    /// the program can't read, since nobody can promise that it runs.
    InPerson { account: AccountNumber, op: Vec<u8> } = 0,
    /// For whom the program asked, of the choice it keeps open in approvals under `key`: whose requests
    /// go through unasked where a signer of it agrees ahead. Null where a yes ahead doesn't answer it.
    AskedFor { key: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    InPerson(bool) = 0,
    AskedFor(Option<AccountNumber>),
}

pub trait Ahead: Program {
    fn in_person(_account: AccountNumber, _op: &Self::Op) -> bool {
        false
    }

    fn asked_for(_: &QueryCtx, _key: &str) -> Result<Option<AccountNumber>, Error> {
        Ok(None)
    }
}

pub fn take<A: Ahead>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<A: Ahead>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::InPerson { account, op } => {
            let waits = abi::decode(&op).map_or(true, |op| A::in_person(account, &op));
            Ok(Reply::InPerson(waits))
        }
        Query::AskedFor { key } => A::asked_for(ctx, &key).map(Reply::AskedFor),
    }
}

/// What a program without the trait answers with, one from before there were traits among them.
fn does_not_say(refused: &Error) -> bool {
    matches!(
        refused.code.as_str(),
        code::UNSUPPORTED | code::INVALID_INPUT
    )
}

/// A program that doesn't say refuses no op for having been agreed to ahead.
pub fn in_person(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
    op: Vec<u8>,
) -> Result<bool, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::InPerson { account, op }) {
        Ok(Reply::InPerson(waits)) => Ok(waits),
        Ok(other) => Err(unexpected_reply(program, "InPerson", &other)),
        Err(refused) if does_not_say(&refused) => Ok(false),
        Err(refused) => Err(refused),
    }
}

/// Nobody for a choice of a program that doesn't say.
pub fn asked_for(
    ctx: &QueryCtx,
    program: &ProgramId,
    key: String,
) -> Result<Option<AccountNumber>, Error> {
    match ask_of::<Op>(ctx, program.clone(), &Query::AskedFor { key }) {
        Ok(Reply::AskedFor(by)) => Ok(by),
        Ok(other) => Err(unexpected_reply(program, "AskedFor", &other)),
        Err(refused) if does_not_say(&refused) => Ok(None),
        Err(refused) => Err(refused),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
