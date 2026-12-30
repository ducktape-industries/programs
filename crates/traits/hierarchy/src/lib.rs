//! The `hierarchy` trait: where the network's resources sit, whoever keeps it. Each program tells what
//! it makes, moves and removes, and asks whom one is kept for, since that account alone reads it then; a
//! screen asks where its own sit and files them. An address is a resource's `duck://` path without the
//! network, as `ducklink::path` spells it.
pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, call_of, filled_by};
use program::{Error, ExecCtx, ProgramId, QueryCtx, unexpected_reply};
pub use store::{PageRequest, PageRows};

program::within!("hierarchy");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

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

/// Where somebody files a resource.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Place {
    /// Last in the folder these names lead to from the top, each folder made where it is not there.
    Folders(Vec<String>) = 0,
    /// Under another resource, by its address.
    Under { address: String, spot: Spot } = 1,
    /// Under nothing it sits under now.
    Out = 2,
}

/// Where among what sits under one resource, by address.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Spot {
    Last = 0,
    Before(String) = 1,
    After(String) = 2,
}

/// Where a resource sits.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sits {
    /// From the top down, what it sits right under last; empty for one at the top.
    pub within: Vec<Step>,
    /// Its place among what sits beside it: what sorts lower stands first.
    pub position: Vec<u8>,
}

/// One level something sits within.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Step {
    /// A folder, by its number, with its place among what sits beside it.
    Folder {
        folder: u64,
        name: String,
        position: Vec<u8>,
    } = 0,
    /// Another resource, by its address.
    Resource(String) = 1,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Told again, a resource's members are these, and its program is asked anew whether it
    /// is over, finished (`store::standings`) or put away (`store::things`): what is over is listed
    /// nowhere until it is told of again as it goes on.
    Made(Vec<crate::Made>) = 0,
    /// Each is gone, and all beneath its address.
    Ended(Vec<String>) = 1,
    /// Each goes by its second address from now on, and all beneath it.
    Moved(Vec<(String, String)>) = 2,
    /// The telling program has told every resource it has, so an address it did not tell names none.
    ToldAll = 3,
    /// The one that ended is there again, where it was and with what it held.
    BroughtBack(String) = 4,
    /// Somebody puts a resource somewhere. What they keep for themselves alone is never shown to others by
    /// it: such a place is refused.
    File { address: String, place: Place } = 5,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The account each is kept for, which alone reads and changes it, in the order asked; none for
    /// one that is not kept.
    #[ask(Reply::Kept(Vec<Option<AccountNumber>>))]
    Kept { addresses: Vec<String> } = 0,
    /// Where each sits, in the order asked; none for one nobody put anywhere.
    #[ask(Reply::Located(Vec<Option<Sits>>))]
    Located { addresses: Vec<String> } = 1,
    /// Whether anything is listed right under each, in the order asked.
    #[ask(Reply::Holds(Vec<bool>))]
    Holds { addresses: Vec<String> } = 2,
    /// The addresses of what is listed right under a resource, in its order there.
    #[ask(Reply::Beneath(PageRows<String>))]
    Beneath { address: String, page: PageRequest } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Kept(Vec<Option<AccountNumber>>) = 0,
    Located(Vec<Option<Sits>>) = 1,
    Holds(Vec<bool>) = 2,
    Beneath(PageRows<String>) = 3,
}

/// What a program tells is of its own resources alone; `file` is an account's act, on what it may move.
pub trait Hierarchy {
    fn made(ctx: &ExecCtx, made: Vec<Made>) -> Result<(), Error>;

    fn ended(ctx: &ExecCtx, addresses: Vec<String>) -> Result<(), Error>;

    fn moved(ctx: &ExecCtx, moves: Vec<(String, String)>) -> Result<(), Error>;

    fn told_all(ctx: &ExecCtx) -> Result<(), Error>;

    fn brought_back(ctx: &ExecCtx, address: String) -> Result<(), Error>;

    fn file(ctx: &ExecCtx, address: String, place: Place) -> Result<(), Error>;

    fn kept(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<AccountNumber>>, Error>;

    fn located(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<Option<Sits>>, Error>;

    fn holds(ctx: &QueryCtx, addresses: Vec<String>) -> Result<Vec<bool>, Error>;

    fn beneath(
        ctx: &QueryCtx,
        address: String,
        page: PageRequest,
    ) -> Result<PageRows<String>, Error>;
}

pub fn take<H: Hierarchy>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Made(made) => H::made(ctx, made),
        Op::Ended(addresses) => H::ended(ctx, addresses),
        Op::Moved(moves) => H::moved(ctx, moves),
        Op::ToldAll => H::told_all(ctx),
        Op::BroughtBack(address) => H::brought_back(ctx, address),
        Op::File { address, place } => H::file(ctx, address, place),
    }
}

pub fn answer<H: Hierarchy>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Kept { addresses } => H::kept(ctx, addresses).map(Reply::Kept),
        Query::Located { addresses } => H::located(ctx, addresses).map(Reply::Located),
        Query::Holds { addresses } => H::holds(ctx, addresses).map(Reply::Holds),
        Query::Beneath { address, page } => H::beneath(ctx, address, page).map(Reply::Beneath),
    }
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
