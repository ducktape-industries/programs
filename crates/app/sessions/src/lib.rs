//! sessions: the role that records a room's session, which a member node runs off chain from the
//! room program's own code, period by period, and settles a tick whose root the node forged.
mod by_trait;
mod rules;
#[cfg(test)]
mod tests;
mod tools;
mod upgrade;

use ::program::{Error, ExecCtx, Need, Program, QueryCtx, carrier_unasked};
use abi::carrier;
pub use rules::{BARRED, CHECKED, COMMITS, FAILURES, LOG_KIND, SESSIONS, SETTLED};
pub use sessions_contract::*;

pub struct Sessions;

impl Program for Sessions {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Sessions: sessions_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = rules::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ upgrade::MOVES.len() }>(upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<tools::Ops, tools::Queries>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, upgrade::carry_on)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let by_a_members_node = matches!(
            op,
            Op::Claim(_)
                | Op::Commit(_)
                | Op::Release(_)
                | Op::Fail { .. }
                | Op::Checked { .. }
                | Op::Settle { .. }
                | Op::Unsigned { .. }
        );
        if !by_a_members_node {
            ctx.signed_by_an_account()?;
        }
        match op {
            Op::Declare { room, declared } => rules::declare(ctx, room, declared),
            Op::Claim(session) => rules::claim(ctx, session),
            Op::Commit(log) => {
                rules::commit(ctx, log).map(|index| ctx.set_return_data(abi::encode(&index)))
            }
            Op::Release(session) => rules::release(ctx, session),
            Op::Settle {
                session,
                commit,
                position,
                state,
            } => rules::settle(ctx, session, commit, position, state),
            Op::Unsigned {
                session,
                commit,
                position,
                input,
            } => rules::unsigned(ctx, session, commit, position, input),
            Op::Lift { node } => rules::lift(ctx, node),
            Op::Fail {
                session,
                code,
                reason,
                detail,
            } => rules::fail(ctx, session, code, reason, detail),
            Op::Checked { session, commits } => rules::checked(ctx, session, commits),
            Op::CarryOn => upgrade::carry_on(ctx),
            Op::LetGo(session) => rules::let_go(ctx, &session),
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        use carrier::sessions::Act;
        let op = match act {
            carrier::Act::Sessions(Act::Claim(session)) => Op::Claim(session),
            carrier::Act::Sessions(Act::Commit(log)) => Op::Commit(log),
            carrier::Act::Sessions(Act::Release(session)) => Op::Release(session),
            carrier::Act::Sessions(Act::Settle {
                session,
                commit,
                position,
                state,
            }) => Op::Settle {
                session,
                commit,
                position,
                state,
            },
            carrier::Act::Sessions(Act::Unsigned {
                session,
                commit,
                position,
                input,
            }) => Op::Unsigned {
                session,
                commit,
                position,
                input,
            },
            carrier::Act::Sessions(Act::Fail {
                session,
                code,
                reason,
                detail,
            }) => Op::Fail {
                session,
                code,
                reason,
                detail,
            },
            carrier::Act::Sessions(Act::Checked { session, commits }) => {
                Op::Checked { session, commits }
            }
            other => return Err(carrier_unasked(&other)),
        };
        Self::execute(ctx, op)
    }

    fn carrier_access(_ctx: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Sessions(_) => Ok(Vec::new()),
            other => Err(carrier_unasked(other)),
        }
    }

    fn read(ctx: &QueryCtx, read: carrier::Read) -> Result<carrier::Answer, Error> {
        use carrier::sessions::{Answer, Read};
        let answer = match read {
            carrier::Read::Sessions(Read::Commits {
                session,
                after,
                limit,
            }) => Answer::Commits(rules::commits(ctx, &session, after, limit)?),
            carrier::Read::Sessions(Read::Sessions { after, limit }) => {
                Answer::Sessions(rules::sessions(ctx, after.as_ref(), limit)?)
            }
            other => return Err(carrier_unasked(&other)),
        };
        Ok(carrier::Answer::Sessions(answer))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Session(session) => Reply::Session(rules::session(ctx, &session)?),
            Query::Commits {
                session,
                after,
                limit,
            } => Reply::Commits(rules::commits(ctx, &session, after, limit)?),
            Query::Sessions { after, limit } => {
                Reply::Sessions(rules::sessions(ctx, after.as_ref(), limit)?)
            }
            Query::Barred { after, limit } => Reply::Barred(rules::barred(ctx, after, limit)?),
            Query::Failure(session) => Reply::Failure(rules::failure(ctx, &session)?),
        })
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let room = |session: &abi::session::Session| {
        field(
            "room",
            Value::text(format!("{} {}", session.program, session.room)),
        )
    };
    let (title, fields) = match op {
        Op::Declare {
            room: name,
            declared,
        } => match declared {
            Some(_) => (format!("Declare room {name}'s session"), Vec::new()),
            None => (format!("End room {name}'s session"), Vec::new()),
        },
        Op::Claim(session) => ("Lead a session".to_owned(), vec![room(session)]),
        Op::Commit(log) => (
            format!("Commit ticks {} to {}", log.from, log.to),
            vec![room(&log.session)],
        ),
        Op::Release(session) => ("Stop leading a session".to_owned(), vec![room(session)]),
        Op::Settle {
            session,
            commit,
            position,
            ..
        } => (
            format!("Settle tick {position} of commit {commit}"),
            vec![room(session)],
        ),
        Op::Unsigned {
            session,
            commit,
            position,
            input,
        } => (
            format!("Settle input {input} of tick {position} of commit {commit} as unsigned"),
            vec![room(session)],
        ),
        Op::Lift { node } => (
            "Let a barred computer lead sessions again".to_owned(),
            vec![field("node", Value::bytes(node))],
        ),
        Op::Fail {
            session,
            reason,
            detail,
            ..
        } => (
            "Stop leading a session that cannot run".to_owned(),
            vec![
                room(session),
                field("reason", Value::text(reason.clone())),
                field("detail", Value::text(detail.clone())),
            ],
        ),
        Op::Checked { session, commits } => (
            format!("Dispute none of a session's first {commits} commits"),
            vec![room(session)],
        ),
        Op::CarryOn => (
            "Move sessions' older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::LetGo(session) => (
            "Let go of a session whose program no longer runs".to_owned(),
            vec![room(session)],
        ),
    };
    describe::Description { title, fields }
}
