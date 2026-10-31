//! Town's empty field: session-local authoritative movement and its shared
//! program/view types. Chain state only declares the room and player grants.

mod handler;
pub mod model;
pub mod replay;
pub mod wire;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, Program, QueryCtx};

pub use model::{Facing, Intent, Player, Pose, Position, Vector, sample};
pub use wire::{decode_intent, decode_player, encode_intent, encode_player, player_key};

pub const PROGRAM: &str = "ducktape-industries/town";
pub const ROOM: &str = "field";
pub const COMMIT_EVERY: u64 = 60;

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
    "Town's empty playable field: declares its live session; authenticated movement runs in the session, not in chain transactions."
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
)]
pub enum Query {
    #[tool_query(
        description = "The fixed Town room and its tick/commit cadence. Player positions are session state, not chain state."
    )]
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

pub struct Town;

impl Program for Town {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> program::tools::Tools {
        program::tools::Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Prepare => handler::prepare(ctx),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Room => Ok(Reply::Room(Room {
                program: ctx.env().program.clone(),
                room: ROOM.into(),
                tick_micros: model::TICK_MICROS,
                commit_every: COMMIT_EVERY,
            })),
        }
    }

    fn session(ctx: &ExecCtx, call: abi::session::Call) -> Result<(), Error> {
        handler::session(ctx, call)
    }
}

#[cfg(feature = "program")]
program::export!(Town);

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Prepare => "Prepare the Town room's live session".to_owned(),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}

describe::export!(Op, describe);
