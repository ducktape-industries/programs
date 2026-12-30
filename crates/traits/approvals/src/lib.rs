//! The `approvals` trait: what a program needs a person for. A yes or no on something of its own, for
//! which it hands over two of its own ops, of which the person sends one, and says itself what came of
//! it; or an op of another program that only the person's own key may send.
use std::fmt;

use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::wait;
use program::{Ctx, Error, ExecCtx, ProgramId, QueryCtx};

program::within!("approvals");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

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
    /// The duck:// link of what the question came from, which may be a program's first screen.
    pub from: Option<String>,
}

/// What a person is asked to sign, whichever programs it goes to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Target {
    /// One op, which a signer sends themself.
    Op { program: ProgramId, op: Vec<u8> } = 0,
    /// Several, which a signer sends themself as one: run in order, kept all or none.
    Ops(Vec<(ProgramId, Vec<u8>)>) = 1,
    /// An op of the program that fills a role, through the validators' vote.
    Vote { role: String, op: Vec<u8> } = 2,
}

/// What only a person's own key may send, put before them to sign. What came of it is for the programs
/// it goes to to say.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToSign {
    pub target: Target,
    /// For whoever signs, as a choice's is.
    pub why: String,
    /// Any one of them signs it.
    pub signers: Vec<AccountNumber>,
    /// The duck:// link of the message, task or thing it came from, or of the program whose first
    /// screen it came from.
    pub from: String,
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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Answers the request's number.
    Ask(Choice) = 0,
    /// The program that asked says how its choice ended, in the frame where that happened. A key with
    /// no open choice is settled already.
    Settle { key: String, settled: Settled } = 1,
    /// Answers the request's number.
    AskToSign(ToSign) = 2,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The number of the choice a program has open under that key.
    #[ask(Reply::Open(Option<Number>))]
    Open { program: ProgramId, key: String } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Open(Option<Number>) = 0,
}

pub trait Approvals {
    fn ask(ctx: &ExecCtx, choice: Choice) -> Result<u64, Error>;

    fn settle(ctx: &ExecCtx, key: String, settled: Settled) -> Result<(), Error>;

    fn ask_to_sign(ctx: &ExecCtx, to_sign: ToSign) -> Result<u64, Error>;

    fn open(ctx: &QueryCtx, program: ProgramId, key: String) -> Result<Option<u64>, Error>;
}

pub fn take<A: Approvals>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Ask(choice) => answers(ctx, A::ask(ctx, choice)?),
        Op::Settle { key, settled } => A::settle(ctx, key, settled),
        Op::AskToSign(to_sign) => answers(ctx, A::ask_to_sign(ctx, to_sign)?),
    }
}

fn answers(ctx: &ExecCtx, number: u64) -> Result<(), Error> {
    ctx.set_return_data(abi::encode(&Number(number)));
    Ok(())
}

pub fn answer<A: Approvals>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Open { program, key } => {
            let number = A::open(ctx, program, key)?;
            Ok(Reply::Open(number.map(Number)))
        }
    }
}

/// Asks, and waits for the request's number.
pub async fn ask(ctx: &Ctx, choice: Choice) -> Result<Number, Error> {
    let answer = wait(ctx, &Op::Ask(choice)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

/// Asks somebody to sign, and waits for the request's number; refused where nobody was asked.
pub async fn ask_to_sign(ctx: &Ctx, to_sign: ToSign) -> Result<Number, Error> {
    let answer = wait(ctx, &Op::AskToSign(to_sign)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
