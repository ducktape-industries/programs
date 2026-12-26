//! The `arena` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod game;
pub mod practice;
pub mod relays;

use abi::session::{Declared, Failure};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/arena";
pub const ROOM: &str = "pulse";
pub const COURT: &[u8] = b"court/1";
pub const RUSH: &[u8] = b"rush/1";
pub const RELAYS: &[u8] = b"relays/1";
pub const CADENCE: Declared = Declared {
    tick_micros: 1_000,
    commit_every: 60,
};

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
#[tool_about(
    "Pulse Arena: a public top-down multiplayer shooter. Open its court once, then join through the arena view. Movement, shots and knockouts run in a live session, never as score submissions."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Open the public pulse court. Opening again keeps the game in progress."
    )]
    Open,
}

#[derive(
    Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[tool_query(
        description = "Whether the court is closed, awaiting a leader, recovering or ready to join."
    )]
    #[ask(Reply::Court(Court))]
    Court,
    #[tool_query(
        description = "What the lobby shows: where the court stands, as Court says it, and the reason no node leads it when one tried and could not, else null. Opening a failed court again has the nodes try once more."
    )]
    #[ask(Reply::Lobby(Lobby))]
    Lobby,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Court {
    Closed,
    Opening,
    Recovering,
    Ready,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Lobby {
    pub court: Court,
    pub failure: Option<Failure>,
}

#[derive(Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Court(Court),
    Lobby(Lobby),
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
