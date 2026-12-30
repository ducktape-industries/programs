//! The `rooms` trait: the rooms people talk in, whoever keeps them, and among them the one that each two
//! accounts have to themselves. A room is a resource, so what is said in one, who may say it and what it is
//! called are asked by `messaging` and `resource`; here is what only rooms have.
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
    /// Has a room told what happens at an address of any program (a `duck://` path without the network) and
    /// below it, or no more. Whoever may change the room asks it.
    Hear {
        room: String,
        address: String,
        on: bool,
    } = 0,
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
    /// The open rooms whose name begins so; every open room for an empty start.
    #[ask(Reply::Rooms(PageRows<RoomName>))]
    Named { starts: String, page: PageRequest } = 1,
    /// The rooms told what happens at exactly this address.
    #[ask(Reply::Rooms(PageRows<RoomName>))]
    HeardIn { address: String, page: PageRequest } = 2,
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
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error>;

    fn heard_in(
        ctx: &QueryCtx,
        address: String,
        page: PageRequest,
    ) -> Result<PageRows<RoomName>, Error>;

    fn hear(ctx: &ExecCtx, room: String, address: String, on: bool) -> Result<(), Error>;
}

pub fn take<R: Rooms>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    let Op::Hear { room, address, on } = op;
    R::hear(ctx, room, address, on)
}

pub fn answer<R: Rooms>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Directs { account, page } => R::directs(ctx, account, page).map(Reply::Directs),
        Query::Named { starts, page } => R::named(ctx, starts, page).map(Reply::Rooms),
        Query::HeardIn { address, page } => R::heard_in(ctx, address, page).map(Reply::Rooms),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
