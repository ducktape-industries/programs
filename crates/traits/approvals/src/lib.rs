//! The `approvals` trait: a yes or no a program needs from a person, on something of its own. It
//! hands over two of its own ops, of which the person sends one, and says itself what came of it.
use std::fmt;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use program::within::{Nothing, wait};
use program::{Ctx, Error, ExecCtx, QueryCtx};

program::within!("approvals");

/// The number a request has at the program that keeps it, where the link `<program>/<number>` opens
/// it. Only that program's answer gives one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Number(u64);

impl Number {
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for Number {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(out)
    }
}

/// What a program asks its signers to decide, one open choice under each key of its own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Choice {
    pub key: String,
    /// The op of the asking program that a signer sends for a yes.
    pub approve: Vec<u8>,
    pub decline: Vec<u8>,
    /// For the person who decides, in plain words: its first line stands wherever one line does.
    pub why: String,
    pub signers: Vec<AccountNumber>,
    /// The duck:// link of what the question came from.
    pub from: Option<String>,
}

/// How a choice ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Settled {
    Approved {
        by: AccountNumber,
    } = 0,
    Declined {
        by: AccountNumber,
    } = 1,
    /// Nobody's answer is needed any more.
    TakenBack = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Answers the request's number.
    Ask(Choice) = 0,
    /// The program that asked says how its choice ended, in the frame where that happened. A key with
    /// no open choice is settled already.
    Settle { key: String, settled: Settled } = 1,
}

pub type Query = Nothing;
pub type Reply = Nothing;

pub trait Approvals {
    fn ask(ctx: &ExecCtx, choice: Choice) -> Result<u64, Error>;

    fn settle(ctx: &ExecCtx, key: String, settled: Settled) -> Result<(), Error>;
}

pub fn take<A: Approvals>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Ask(choice) => {
            let number = A::ask(ctx, choice).map(Number)?;
            ctx.set_return_data(abi::encode(&number));
            Ok(())
        }
        Op::Settle { key, settled } => A::settle(ctx, key, settled),
    }
}

pub fn answer<A: Approvals>(_: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {}
}

/// Asks, and waits for the request's number.
pub async fn ask(ctx: &Ctx, choice: Choice) -> Result<Number, Error> {
    let answer = wait(ctx, &Op::Ask(choice)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
