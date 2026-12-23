//! Pulse Arena: one public court. Only the sessions role names its leader;
//! the same session call runs in live play and in settlement.
use ::program::requires::Requires;
use abi::ProgramId;
use abi::session::{Call, Event, Failure, INPUT_TRACKS, STATE_TRACK, Session};
pub use arena_contract::*;
use game::{Control, Round};
use program::schema::{Table, table_at};
use program::{Error, ExecCtx, Principal, Program, QueryCtx, code, live};
use sessions_contract as sessions;

const INPUTS: &[u8] = b"input/1/";

pub struct Arena;

impl Program for Arena {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [Table] = &[
        table_at::<game::Game>(COURT),
        table_at::<game::Rush>(RUSH),
        table_at::<relays::Relays>(RELAYS),
        table_at::<u64>(INPUTS),
    ];

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const REQUIRES: Requires = Requires {
        programs: &["ducktape-industries/sessions"],
        halo: None,
    };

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

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let role = ctx.env().role(abi::role::SESSIONS)?.clone();
        let session = Session {
            program: ctx.env().program.clone(),
            room: ROOM.into(),
        };
        Ok(match query {
            Query::Court => Reply::Court(court(ctx, &role, session)?),
            Query::Lobby => Reply::Lobby(Lobby {
                court: court(ctx, &role, session.clone())?,
                failure: failure(ctx, &role, session)?,
            }),
        })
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
                let mut key = INPUTS.to_vec();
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

fn court(ctx: &QueryCtx, role: &ProgramId, session: Session) -> Result<Court, Error> {
    let ask = sessions::Query::Session(session);
    let answer = ctx.query::<_, sessions::Reply>(role.clone(), &ask)?;
    let sessions::Reply::Session(row) = answer else {
        return Err(program::unexpected_reply(role, "Session", &answer));
    };
    Ok(match row {
        None => Court::Closed,
        Some(row) if row.ended => Court::Closed,
        Some(row) if !row.redo.is_empty() => Court::Recovering,
        Some(row) if row.leader.is_none() => Court::Opening,
        Some(_) => Court::Ready,
    })
}

fn failure(ctx: &QueryCtx, role: &ProgramId, session: Session) -> Result<Option<Failure>, Error> {
    let ask = sessions::Query::Failure(session);
    match ctx.query::<_, sessions::Reply>(role.clone(), &ask)? {
        sessions::Reply::Failure(failure) => Ok(failure),
        other => Err(program::unexpected_reply(role, "Failure", &other)),
    }
}

pub fn describe(Op::Open: &Op) -> describe::Description {
    describe::Description {
        title: "Open Pulse Arena for everyone".into(),
        fields: Vec::new(),
    }
}
