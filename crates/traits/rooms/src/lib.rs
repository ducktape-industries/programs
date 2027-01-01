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
    /// Whether people sit in the room, so that what is said there is said to them and not to agents and
    /// programs alone. A room that people of another network read, or that everybody reads with no seat
    /// kept, counts as having some. None where there is no such room.
    #[ask(Reply::HasPeople(Option<bool>))]
    HasPeople { room: String } = 2,
    /// Whether the room is shared with another network, whose accounts read what is said there: a room
    /// linked to one of theirs, or a direct room with one of them. No where there is no such room.
    #[ask(Reply::SharedAcross(bool))]
    SharedAcross { room: String } = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Directs(PageRows<String>) = 0,
    Rooms(PageRows<RoomName>) = 1,
    HasPeople(Option<bool>) = 2,
    SharedAcross(bool) = 3,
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

    fn has_people(ctx: &QueryCtx, room: String) -> Result<Option<bool>, Error>;

    /// No room is, for whoever keeps the rooms of one network alone.
    fn shared_across(_: &QueryCtx, _: String) -> Result<bool, Error> {
        Ok(false)
    }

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
        Query::HasPeople { room } => R::has_people(ctx, room).map(Reply::HasPeople),
        Query::SharedAcross { room } => R::shared_across(ctx, room).map(Reply::SharedAcross),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
