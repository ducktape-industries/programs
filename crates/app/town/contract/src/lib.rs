//! The `town` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod model;
pub mod wire;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model::{Facing, Intent, Player, Pose, Position, Vector, sample};
pub use wire::{decode_player, encode_intent, player_key};

pub const PROGRAM: &str = "ducktape-industries/town";
pub const ROOM: &str = "field";

/// Chain operations never accept a player row or a client-selected position.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Described,
)]
#[tool_about(
    "Town, a shared space people walk around in together, for hanging out. Use it when people want somewhere to meet that is not a room or a call. Someone opens it once with prepare, and from then on anyone on the network goes in by opening Town in the app. Walking about is live and never on chain: a node leads the town's session, and ducktape-industries/sessions says whether one does and, where none does, why."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Open the town, so everyone on the network may go in and walk, by declaring its live session and granting everyone a place in it. Once is enough: sent again while it is open it changes nothing and moves no one. Where sessions Failure says why no node leads the town, sending it again has the nodes try once more. An account."
    )]
    Prepare,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[tool_query(
        description = "The town's one room as its live session names it, and how often that ticks and is committed. It is answered whether or not the town is open: sessions Session with this program and room is null until prepare opened it, and names the node that leads it."
    )]
    #[ask(Reply::Room(Room))]
    Room,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Room {
    pub program: String,
    pub room: String,
    pub tick_micros: u64,
    pub commit_every: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Room(Room),
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
