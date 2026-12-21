//! Pulse Arena: one public court. Only the sessions role names its leader;
//! the same session call runs in live play and in settlement.

pub mod game;
pub mod practice;
pub mod relays;

use abi::session::{Call, Declared, Event, INPUT_TRACKS, STATE_TRACK, Session};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use game::{Control, Round};
use program::{Error, ExecCtx, Principal, Program, QueryCtx, code, live};
use sessions_contract as sessions;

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
        description = "Open the public pulse court. Opening again keeps the game in progress."
    )]
    Open,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema, program::Described)]
pub enum Query {
    #[tool_query(
        description = "Whether the court is closed, awaiting a leader, recovering or ready to join."
    )]
    Court,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Court {
    Closed,
    Opening,
    Recovering,
    Ready,
}

#[derive(Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Court(Court),
}

pub struct Arena;

impl Program for Arena {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> program::tools::Tools {
        program::tools::Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, Op::Open: Op) -> Result<(), Error> {
        sessions::declare(ctx, ROOM, Some(CADENCE))?;
        let players = live::Grant {
            publish: vec![format!("{INPUT_TRACKS}/{{account}}")],
            subscribe: vec![STATE_TRACK.into()],
        };
        live::grant(ctx, ROOM, None, players);
        Ok(())
    }

    fn query(ctx: &QueryCtx, Query::Court: Query) -> Result<Reply, Error> {
        let role = ctx.env().role(abi::role::SESSIONS)?.clone();
        let session = Session {
            program: ctx.env().program.clone(),
            room: ROOM.into(),
        };
        let ask = sessions::Query::Session(session);
        let answer = ctx.query::<_, sessions::Reply>(role.clone(), &ask)?;
        let sessions::Reply::Session(row) = answer else {
            return Err(program::unexpected_reply(&role, "Session", &answer));
        };
        let court = match row {
            None => Court::Closed,
            Some(row) if row.ended => Court::Closed,
            Some(row) if !row.redo.is_empty() => Court::Recovering,
            Some(row) if row.leader.is_none() => Court::Opening,
            Some(_) => Court::Ready,
        };
        Ok(Reply::Court(court))
    }

    fn session(ctx: &ExecCtx, call: Call) -> Result<(), Error> {
        let id = call.input.account;
        if ctx.env().sender != Some(Principal::Account(id)) {
            return Err(Error::new(
                code::UNAUTHORIZED,
                "arena input sender mismatch",
            ));
        }
        let mut round = Round {
            game: ctx.record(COURT)?.unwrap_or_default(),
            rush: ctx.record(RUSH)?.unwrap_or_default(),
            relays: ctx.record(RELAYS)?.unwrap_or_default(),
        };
        round.advance(call.tick);
        match call.input.event {
            Event::Joined => round.game.join(id),
            Event::Left => round.leave(id),
            Event::Sent(sent) => {
                let mut key = b"input/1/".to_vec();
                key.extend(abi::encode(&(id, sent.key)));
                let previous = ctx.record::<u64>(&key)?;
                if previous.is_none_or(|seq| sent.seq > seq) {
                    ctx.put(key, &sent.seq);
                    if let Some(control) = Control::read(&sent.body) {
                        round.steer(id, control);
                    }
                }
            }
        }
        ctx.put(COURT.to_vec(), &round.game);
        ctx.put(RUSH.to_vec(), &round.rush);
        ctx.put(RELAYS.to_vec(), &round.relays);
        Ok(())
    }
}

pub fn describe(Op::Open: &Op) -> describe::Description {
    describe::Description {
        title: "Open Pulse Arena for everyone".into(),
        fields: Vec::new(),
    }
}
