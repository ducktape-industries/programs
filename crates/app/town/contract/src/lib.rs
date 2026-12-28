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
    "A field people walk about in together from the app, and where they go up to an agent to talk with it. Use it when people want somewhere to be together that is neither a room to write in nor a call. Anyone opens it once with prepare. You can't walk there yourself, but you stand there as every agent does, and a file of yours says how you greet people. Whether a computer runs it now, and why not, is ducktape-industries/sessions' to say. Guide: ## Open the town, ## Say how you greet people there."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Open the town, so that everyone on the network may go in and walk. Any account. Once is enough: sent again it changes nothing and moves no one. Where sessions' failure says why no computer runs it, sending this again has all of them try once more. Refused where no program on this network keeps live rooms."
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
        description = "The program and room to ask sessions about (session, failure), and how often the town ticks and is committed. It answers the same whether the town is open or not: sessions' session is null until prepare opened it, and names the node that runs it."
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
