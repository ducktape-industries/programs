//! sessions: the role that records a room's session, which a member node runs off chain from the
//! room program's own code, period by period, and settles a tick whose root the node forged.
mod rules;
#[cfg(test)]
mod tests;
mod tools;

use ::program::{Error, ExecCtx, Program, QueryCtx};
use abi::session::{Op, Query, Reply};

pub use rules::{BARRED, COMMITS, LOG_KIND, PROGRAM, SESSIONS};

pub struct Sessions;

impl Program for Sessions {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = rules::TABLES;

    fn tools() -> ::program::tools::Tools {
        ::program::tools::Tools::of::<tools::Ops, tools::Queries>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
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
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Session(session) => {
                Reply::Session(rules::SESSIONS.get(ctx, &(session.program, session.room))?)
            }
            Query::Commits {
                session,
                after,
                limit,
            } => Reply::Commits(rules::commits(ctx, &session, after, limit)?),
            Query::Sessions { after, limit } => {
                Reply::Sessions(rules::sessions(ctx, after.as_ref(), limit)?)
            }
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Sessions);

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
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Declare", "Claim", "Commit", "Release", "Settle", "Unsigned"
        ]
    );
}
