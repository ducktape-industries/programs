//! The `followed` trait: what a program answers to a question, and which rows it was read from. Code that
//! runs on a computer follows those rows, and so hears of each change of the answer whichever program
//! gives it and however that one keeps what it knows. What implements it and how it is followed: README.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use program::followed::{Answered, Query, Reply, Rows, answer};
use program::within::Nothing;
use program::{Error, ExecCtx};

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
mod placed;
pub use placed::{follow, follow_each, follow_of, is_of};

program::within!("followed", of_an_address);

/// Nothing is done to a program by this trait: it is only asked.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

pub fn take<P>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
