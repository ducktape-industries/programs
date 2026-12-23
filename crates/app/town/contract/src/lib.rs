//! The `town` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod model;
pub mod replay;
pub mod wire;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model::{Facing, Intent, Player, Pose, Position, Vector, sample};
pub use wire::{decode_intent, decode_player, encode_intent, encode_player, player_key};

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
    "A shared space people walk around in together. Town's empty playable field: declares its live session; authenticated movement runs in the session, not in chain transactions."
)]
pub enum Op {
    #[tool_op(
        description = "Prepare the fixed Town room's live grants and session declaration. Idempotent; changes no player position."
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
        description = "The fixed Town room and its tick/commit cadence. Player positions are session state, not chain state."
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
