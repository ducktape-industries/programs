//! What a person lets others do as them: whom, which ops, and what was done so.
use abi::ProgramId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Cause, Error, Origin, QueryCtx, unauthorized, unexpected_reply};

use crate::{AccountNumber, Query, Reply};

/// Whom a person entrusts an op to.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Holder {
    /// A person's account or an agent's, of this network.
    Account(AccountNumber),
    /// Each member of the group that owns the network, as it is when they act.
    Owners,
}

/// An op of a program, by the name JSON gives it, as `squash_merge`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NamedOp {
    pub program: ProgramId,
    pub op: String,
}

/// One op `account` entrusted to `to`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entrusted {
    pub account: AccountNumber,
    pub to: Holder,
    pub op: NamedOp,
    pub since: u64,
    /// Whether it may be used now. An account that is stopped, or that came under another person
    /// since, may not use it.
    pub stands: bool,
}

/// One op that `by` had sent as `account`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DoneFor {
    pub account: AccountNumber,
    pub by: AccountNumber,
    pub op: NamedOp,
    pub time: u64,
    pub height: u64,
}

/// An op a screen or a record names by who sent it, the program it went to and the height it ran at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SentAt {
    pub account: AccountNumber,
    pub program: ProgramId,
    pub height: u64,
}

/// Who had the op that runs now sent as its sender (`ActFor`): nobody where the sender acts for
/// themselves.
pub fn had_it_sent(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    let ticket = match (&env.cause, &env.origin) {
        (Cause::Call { ticket }, Origin::Signed(key)) if key.is_empty() => *ticket,
        _ => return Ok(None),
    };
    let identity = env.role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::SentBy { ticket })? {
        Reply::Number(by) => Ok(by),
        other => Err(unexpected_reply(&identity, "Number", &other)),
    }
}

/// Refuses an op that somebody else had sent as its sender, whatever that person entrusted. An op asks it
/// that speaks in its sender's name, as a message does, that uses what others entrusted to its sender, or
/// that counts on the sender having read its warning, as one that opens their computer to a program does.
pub fn in_person(ctx: &QueryCtx) -> Result<(), Error> {
    match had_it_sent(ctx)? {
        None => Ok(()),
        Some(by) => Err(unauthorized(format!(
            "this is done in person only, so account {by} cannot have it sent as somebody else. Send it as account {by} itself, saying whom it is for, or ask that person to sign it (approvals)"
        ))),
    }
}

/// Those of `accounts` that `by` may act as now for the op of `program` that JSON names `op`.
pub fn entrusted_by(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by: AccountNumber,
    op: NamedOp,
) -> Result<Vec<AccountNumber>, Error> {
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::MayActFor {
        by,
        op,
        accounts: accounts.to_vec(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::MayActFor(accounts) => Ok(accounts),
        other => Err(unexpected_reply(&identity, "MayActFor", &other)),
    }
}
