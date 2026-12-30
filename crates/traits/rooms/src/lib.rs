//! The `rooms` trait: the rooms people talk in, whoever keeps them, and among them the one that each two
//! accounts have to themselves. A room is a resource, so what is said in one, who may say it and what it is
//! called are asked by `messaging` and `resource`; here is what only rooms have. A link of whoever keeps
//! them opens a room by its id, and a message there by that and its seq ([`link_tail`]).
pub mod direct;
pub mod lines;

pub use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};
pub use resource_trait::{Address, Resource};
use serde::{Deserialize, Serialize};
pub use store::{PageRequest, PageRows};

program::within!("rooms");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// The kind of the resource a room is.
pub const ROOM: &str = "room";

/// The room `id` of the program `keeper`.
pub fn room(keeper: &str, id: &str) -> Resource {
    Resource::new(keeper, ROOM, id)
}

/// What a link to a room, or to a message in it, says after the name of whoever keeps the rooms.
pub fn link_tail(room: &str, seq: Option<u64>) -> Vec<String> {
    let seq = seq.map(|seq| seq.to_string());
    [room.to_owned()].into_iter().chain(seq).collect()
}

/// Which rooms are asked for by how something of theirs begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum By {
    Name = 0,
    /// For who names rooms ahead of their being there, as an agent's settings do.
    Id = 1,
}

/// A room as a list of them shows it.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct RoomName {
    pub id: String,
    pub name: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Act,
)]
#[act(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Opens the room the sender and `with` have to themselves, which [`direct::with`] names; where it is
    /// open, nothing changes.
    OpenDirect { with: AccountNumber } = 0,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The direct rooms open between the account and anyone, by id.
    #[ask(Reply::Directs(PageRows<String>))]
    Directs {
        account: AccountNumber,
        page: PageRequest,
    } = 0,
    /// The open rooms whose name, or whose id, begins so; every open room for an empty start.
    #[ask(Reply::Rooms(PageRows<RoomName>))]
    Named {
        starts: String,
        by: By,
        page: PageRequest,
    } = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Directs(PageRows<String>) = 0,
    Rooms(PageRows<RoomName>) = 1,
}

pub trait Rooms {
    fn directs(
        ctx: &QueryCtx,
        account: AccountNumber,
        page: PageRequest,
    ) -> Result<PageRows<String>, Error>;

    fn named(
        ctx: &QueryCtx,
        starts: String,
        by: By,
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error>;

    fn open_direct(ctx: &ExecCtx, with: AccountNumber) -> Result<(), Error>;
}

pub fn take<R: Rooms>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::OpenDirect { with } => R::open_direct(ctx, with),
    }
}

pub fn answer<R: Rooms>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Directs { account, page } => R::directs(ctx, account, page).map(Reply::Directs),
        Query::Named { starts, by, page } => R::named(ctx, starts, by, page).map(Reply::Rooms),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
