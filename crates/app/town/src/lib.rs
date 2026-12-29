//! Town's empty field: session-local authoritative movement and its shared
//! program/view types. Chain state only declares the room and player grants.
mod handler;
pub mod wire;

use ::program::requires::Requires;
use program::schema::{Table, table_at};
use program::{Error, ExecCtx, Program, QueryCtx};
pub use town_contract::*;
pub use wire::{decode_intent, encode_player};

pub const COMMIT_EVERY: u64 = 60;

pub struct Town;

impl Program for Town {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[
        table_at::<wire::PlayerRow>(wire::PLAYER_PREFIX),
        sessions_trait::turns::TABLE,
    ];

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const REQUIRES: Requires = Requires {
        programs: &[
            "ducktape-industries/chat",
            "ducktape-industries/files",
            "ducktape-industries/harness",
            "ducktape-industries/compute",
        ],
        roles: &[::program::abi::role::SESSIONS],
        halo: None,
    };

    fn tools() -> program::tools::Tools {
        program::tools::Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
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

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Prepare => "Prepare the Town room's live session".to_owned(),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}
