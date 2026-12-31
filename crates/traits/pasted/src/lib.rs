//! The `pasted` trait: what a program makes of an address somebody pastes. A screen that has a box for one,
//! such as "add a calendar by its address", asks every program that speaks it, so whichever can read such an
//! address brings its things here, and the screen knows none of them.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{Nothing, ask_of};
use program::{Error, ExecCtx, ProgramId, QueryCtx};

program::within!("pasted", of_an_address);

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to a program by this trait: what it makes of an address it does by an op of
/// its own, which whoever pasted it sends.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// What a program makes of pasted words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Taken {
    /// It can't read them.
    No = 0,
    /// It brings the thing here once the reader sends it this op of its own.
    ByOp(Vec<u8>) = 1,
    /// The thing is here: the rest of the link that opens it. `silent` says why nothing of it was read yet,
    /// where that is so, and `lets_go` is its op by which the reader has it brought no more, where they
    /// may.
    Here {
        path: Vec<String>,
        silent: Option<String>,
        lets_go: Option<Vec<u8>>,
    } = 2,
    /// It reads such an address, and doesn't take this one, for this reason.
    Not(String) = 3,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// What the program makes of what `reader` pasted.
    #[ask(Reply::Takes(Taken))]
    Takes {
        words: String,
        reader: AccountNumber,
    } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Takes(Taken) = 0,
}

pub trait TakesPasted {
    fn takes(ctx: &QueryCtx, words: String, reader: AccountNumber) -> Result<Taken, Error>;
}

pub fn take<P: TakesPasted>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<P: TakesPasted>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Takes { words, reader } => P::takes(ctx, words, reader).map(Reply::Takes),
    }
}

/// What `program` makes of what `reader` pasted.
pub fn takes(
    ctx: &QueryCtx,
    program: &ProgramId,
    words: &str,
    reader: AccountNumber,
) -> Result<Taken, Error> {
    let asked = Query::Takes {
        words: words.to_owned(),
        reader,
    };
    let Reply::Takes(taken) = ask_of::<Op>(ctx, program.clone(), &asked)?;
    Ok(taken)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
