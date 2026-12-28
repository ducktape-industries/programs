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
    "Pulse Arena, a quick game several people play at once in the app: ships, ten points to win, over in minutes. Reach for it when people want a break together. Anyone opens the one public court with open, once for good, and gives people its link; nobody is invited and no score is kept. You can't play yourself. {\"lobby\": null} says whether people can come in and, where no computer runs the court, why. Guide: ## Open the court for people, ## How it is played."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Open the public court, so that anyone may come in from the app. Any account. Once is enough: sent again it leaves a game that runs alone, and where lobby gives a failure it has every computer try once more."
    )]
    Open,
}

#[derive(
    Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described, ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[tool_query(
        description = "How the court stands: closed (send open), opening (a computer is about to take it), recovering (one is catching up on the game) or ready (come in). lobby says the same with the reason where it could not be opened, so ask that one."
    )]
    #[ask(Reply::Court(Court))]
    Court,
    #[tool_query(
        description = "How the court stands: closed (send open), opening (a computer is about to take it), recovering (one is catching up on the game) or ready (come in); and in failure, why no computer runs it where one tried and could not, else null. After a failure, open has all of them try once more."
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
