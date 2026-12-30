//! What a person lets others do as them: which ops, on what ground, and what was done so.
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Cause, Error, ExecCtx, Origin, QueryCtx, unauthorized, wrong_state};

use crate::ask;

/// An op of a program, by the name JSON gives it, as `squash_merge`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NamedOp {
    pub program: ProgramId,
    pub op: String,
}

impl NamedOp {
    /// The op and its program as a person reads them: `squash merge` and `Forge`.
    pub fn spoken(&self) -> (String, String) {
        let program = self.program.rsplit('/').next().unwrap_or_default();
        let mut letters = program.chars();
        let first = letters.next().map(char::to_uppercase);
        let program = first.into_iter().flatten().chain(letters).collect();
        (self.op.replace('_', " "), program)
    }
}

/// Why an account may act as another, or a key as an account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Ground {
    /// This one is that account, or an agent under it through however many managers, none of them stopped.
    Under(AccountNumber) = 0,
    /// That person entrusted `by` with this op.
    Entrusted { by: AccountNumber, op: NamedOp } = 1,
    /// That person agreed ahead to whatever this one asks of them.
    Agreed(AccountNumber) = 2,
    /// The key signed for that account at the block `since` or later.
    Key { key: Vec<u8>, since: u64 } = 3,
}

/// What is done as somebody who let another do it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Doing {
    /// These ops, sent as that person, all or none.
    Ops(Vec<WholeOp>) = 0,
    /// An op of the sending program's own, by the name JSON gives it, which that program does itself.
    Own(String) = 1,
}

abi::words! {
    /// On whose word somebody did something as a person.
    pub enum Leave {
        /// The person entrusted them with that op.
        Entrusted = 0,
        /// The person agreed ahead to whatever they ask.
        Agreed = 1,
    }
}

/// That something was done as somebody, on which ground, and what each op of [`Doing::Ops`] answered.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Acted {
    pub on: Leave,
    pub answers: Vec<Vec<u8>>,
}

/// One op that `by` had done as `account`.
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

/// An op that ran: the one that runs now, by the ticket of the call that is it, or one of the past.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Ran {
    Now(u64) = 0,
    At(SentAt) = 1,
}

/// An op of a program as its bytes, as somebody would send it themselves.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WholeOp {
    pub program: ProgramId,
    pub op: Vec<u8>,
}

/// Who had the op that runs now done as its sender (`ActAs`): nobody where the sender acts for
/// themselves.
pub fn had_it_sent(ctx: &QueryCtx) -> Result<Option<AccountNumber>, Error> {
    let env = ctx.env();
    let ticket = match (&env.cause, &env.origin) {
        (Cause::Call { ticket }, Origin::Signed(key)) if key.is_empty() => *ticket,
        _ => return Ok(None),
    };
    let ops = vec![Ran::Now(ticket)];
    let Some(done) = ctx.ask_role(ask::DoneBy { ops })?.into_iter().next() else {
        return Ok(None);
    };
    let done = done.read().ok_or_else(|| {
        wrong_state(
            "who had this done for its sender is told in a way this program was built before: bring it up to date",
        )
    })?;
    Ok(Some(done.by))
}

/// Refuses an op that somebody else had sent as its sender, whatever that person entrusted. An op asks it
/// that speaks in its sender's name, as a message does, that uses what others entrusted to its sender, or
/// that counts on the sender having read its warning, as one that opens their computer to a program does.
/// A program says of which ops it asks this by the `ahead` trait (`crates/traits/ahead`).
pub fn in_person(ctx: &QueryCtx) -> Result<(), Error> {
    match had_it_sent(ctx)? {
        None => Ok(()),
        Some(by) => Err(not_in_person(by)),
    }
}

/// As `in_person`, for an op that wants its sender to have read a warning: somebody who agreed ahead to
/// whatever this one asks of them read it for all such ops at once.
pub fn in_person_or_agreed(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(by) = had_it_sent(ctx)? else {
        return Ok(());
    };
    match agreed_to(ctx, &[ctx.sender_account()?], by)?.is_empty() {
        true => Err(not_in_person(by)),
        false => Ok(()),
    }
}

fn not_in_person(by: AccountNumber) -> Error {
    unauthorized(format!(
        "this is done in person only, so account {by} cannot have it sent as somebody else. Send it as account {by} itself, saying whom it is for, or ask that person to sign it (approvals)"
    ))
}

/// Those of `accounts` who agreed ahead to whatever `by` asks of them, so that nobody has to ask them.
pub fn agreed_to(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by: AccountNumber,
) -> Result<Vec<AccountNumber>, Error> {
    acts_as(ctx, accounts, Ground::Agreed(by))
}

/// Those of `accounts` that `by` may act as now for the op of `program` that JSON names `op`.
pub fn entrusted_by(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by: AccountNumber,
    op: NamedOp,
) -> Result<Vec<AccountNumber>, Error> {
    acts_as(ctx, accounts, Ground::Entrusted { by, op })
}

/// Those of `accounts` that `by` is, or is an agent under, none on the way up stopped.
pub fn under(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    by: AccountNumber,
) -> Result<Vec<AccountNumber>, Error> {
    acts_as(ctx, accounts, Ground::Under(by))
}

fn acts_as(
    ctx: &QueryCtx,
    accounts: &[AccountNumber],
    on: Ground,
) -> Result<Vec<AccountNumber>, Error> {
    if accounts.is_empty() {
        return Ok(Vec::new());
    }
    let among = accounts.to_vec();
    ctx.ask_role(ask::ActsAs { among, on })
}
