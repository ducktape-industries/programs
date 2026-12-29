//! The `hierarchy` trait: what a program tells the one that keeps where the network's resources sit.
//! Each program tells what it makes, moves and removes, so whatever arranges resources for people
//! knows which there are, and asks whom one is kept for, since that account alone reads it then. An
//! address is a resource's `duck://` path without the network, as `ducklink::path` spells it.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, call_of, filled_by};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};

program::within!("hierarchy");

/// A resource the telling program has.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub address: String,
    /// The accounts it is for alone; none where it is everyone's.
    pub members: Vec<AccountNumber>,
    /// What it was made under, of any program. A part of a thing, as a message is of its room, stands
    /// for the thing.
    pub under: Option<String>,
    /// Who makes it in this very run. What they make under a thing kept for them alone is kept for
    /// them from its first moment, and where they may put nothing the making is refused with it.
    /// What they make for everyone under nothing goes last at the top level, where it is seen. With
    /// none, as when it is told again, it stays where it is, and a place that is refused leaves the
    /// resource without one.
    pub by: Option<AccountNumber>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Told again, a resource's members are these, and its program is asked anew whether it
    /// is over, finished (`store::standings`) or put away (`store::things`): what is over is listed
    /// nowhere until it is told of again as it goes on.
    Made(Vec<Made>) = 0,
    /// Each is gone, and all beneath its address.
    Ended(Vec<String>) = 1,
    /// Each goes by its second address from now on, and all beneath it.
    Moved(Vec<(String, String)>) = 2,
    /// The telling program has told every resource it has, so an address it did not tell names none.
    ToldAll = 3,
    /// The one that ended is there again, where it was and with what it held.
    BroughtBack(String) = 4,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The account each is kept for, which alone reads and changes it, in the order asked; none for
    /// one that is not kept.
    Kept { addresses: Vec<String> } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Kept(Vec<Option<AccountNumber>>) = 0,
}

/// Each method takes only the resources of the program that calls it.
pub trait Hierarchy {
    fn made(ctx: &ExecCtx, made: Vec<Made>) -> Result<(), Error>;

    fn ended(ctx: &ExecCtx, addresses: Vec<String>) -> Result<(), Error>;

    fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) -> Result<(), Error>;

    fn told_all(ctx: &ExecCtx) -> Result<(), Error>;

    fn brought_back(ctx: &ExecCtx, address: String) -> Result<(), Error>;

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error>;
}

pub fn take<H: Hierarchy>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Made(made) => H::made(ctx, made),
        Op::Ended(addresses) => H::ended(ctx, addresses),
        Op::Moved(moves) => H::moved(ctx, moves),
        Op::ToldAll => H::told_all(ctx),
        Op::BroughtBack(address) => H::brought_back(ctx, address),
    }
}

pub fn answer<H: Hierarchy>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    let Query::Kept { addresses } = query;
    H::kept(ctx, addresses).map(Reply::Kept)
}

pub fn seated(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<Op>(ctx)
}

pub fn tell(ctx: &ExecCtx, op: &Op) {
    if let Some(seat) = seated(ctx) {
        call_of(ctx, seat, op);
    }
}

pub fn made(ctx: &ExecCtx, made: Vec<Made>) {
    if !made.is_empty() {
        tell(ctx, &Op::Made(made));
    }
}

pub fn ended(ctx: &ExecCtx, addresses: Vec<String>) {
    if !addresses.is_empty() {
        tell(ctx, &Op::Ended(addresses));
    }
}

pub fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) {
    if !moves.is_empty() {
        tell(ctx, &Op::Moved(moves));
    }
}

pub fn told_all(ctx: &ExecCtx) {
    tell(ctx, &Op::ToldAll);
}

pub fn brought_back(ctx: &ExecCtx, address: String) {
    tell(ctx, &Op::BroughtBack(address));
}

pub fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error> {
    let asked = addresses.len();
    let reply = ask::<Op>(ctx, &Query::Kept { addresses })?;
    match reply {
        Reply::Kept(kept) if kept.len() == asked => Ok(kept),
        other => Err(unexpected_reply(NAME, "Kept", &other)),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub mod mock;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
