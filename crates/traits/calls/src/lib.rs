//! The `calls` trait: where people talk by voice and video now. The screen of a place shows the call on
//! there, and opens the screen that joins it or starts one, whichever program keeps the calls.
pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::Nothing;
use program::{Error, ExecCtx, QueryCtx};
pub use resource_trait::Address;

program::within!("calls");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// Nothing is done to a program by this trait: people come into a call on the screen it opens.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Op(pub Nothing);

/// A place a call can be held at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    /// Who is in the call on there: nobody where none is on.
    pub joined: Vec<AccountNumber>,
    /// The rest of the link that opens the call there, or starts one, on the screen of the program that
    /// keeps the calls.
    pub path: Vec<String>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How each place stands, in the order asked: none for one no call can be held at. A thread is a
    /// place of its own, so a call in one is not on in its room.
    #[ask(Reply::At(Vec<Option<Open<Held>>>))]
    At { places: Vec<Address> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    At(Vec<Option<Open<Held>>>) = 0,
}

pub trait Calls {
    fn at(ctx: &QueryCtx, places: Vec<Address>) -> Result<Vec<Option<Open<Held>>>, Error>;
}

pub fn take<C: Calls>(_: &ExecCtx, op: Op) -> Result<(), Error> {
    match op.0 {}
}

pub fn answer<C: Calls>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::At { places } => C::at(ctx, places).map(Reply::At),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
