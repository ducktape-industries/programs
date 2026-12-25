use abi::session::{self, Call, Declared, Event, INPUT_TRACKS, STATE_TRACK};
use identity_contract as identity;
use program::{Error, ExecCtx, Principal, Range, code, live};
use sessions_contract::turns;

use crate::{COMMIT_EVERY, ROOM, model, wire};

pub(crate) fn prepare(ctx: &ExecCtx) -> Result<(), Error> {
    // Chain authority is needed here, not in the session handler. The op has
    // fixed values and can only reassert this room's open player policy.
    ctx.sender_account()?;
    // All fallible reads precede writes. The current role row, not a local
    // prepared flag, decides whether a declaration is already in force.
    let role = ctx.env().role(abi::role::SESSIONS)?.clone();
    let town = session::Session {
        program: ctx.env().program.clone(),
        room: ROOM.into(),
    };
    let asked = sessions_contract::Query::Session(town.clone());
    let current = match ctx.query::<_, sessions_contract::Reply>(role.clone(), &asked)? {
        sessions_contract::Reply::Session(row) => row,
        other => return Err(program::unexpected_reply(&role, "Session", &other)),
    };
    let asked = sessions_contract::Query::Failure(town);
    let failed = match ctx.query::<_, sessions_contract::Reply>(role.clone(), &asked)? {
        sessions_contract::Reply::Failure(failure) => failure.is_some(),
        other => return Err(program::unexpected_reply(&role, "Failure", &other)),
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    let own = match ctx.query::<_, identity::Reply>(identity.clone(), &asked)? {
        identity::Reply::Number(Some(account)) => account,
        identity::Reply::Number(None) => {
            return Err(Error::new(code::NOT_FOUND, "Town holds no program account"));
        }
        other => return Err(program::unexpected_reply(&identity, "Account", &other)),
    };
    let declared = Declared {
        tick_micros: model::TICK_MICROS,
        commit_every: COMMIT_EVERY,
    };
    let players = live::Grant {
        publish: vec![format!("{INPUT_TRACKS}/{{account}}")],
        subscribe: vec![STATE_TRACK.into()],
    };
    let player_grant = ctx.record::<live::Grant>(live::key(ROOM, None))?;
    let leader_grant = ctx.record::<live::Grant>(live::key(ROOM, Some(own)))?;
    let declared_already = current.is_some_and(|row| row.declared == declared);
    let players_granted = player_grant.as_ref() == Some(&players);
    let leader_granted = leader_grant == Some(sessions_contract::leading());
    let unchanged = declared_already && !failed && players_granted && leader_granted;
    if unchanged {
        return Ok(());
    }
    // The SDK owns the leader/program-account grant. Redeclaration retains
    // the sessions role's leader, tip and replay queue; it never resets them.
    sessions_contract::declare(ctx, ROOM, Some(declared))?;
    live::grant(ctx, ROOM, None, players);
    Ok(())
}

pub(crate) fn session(ctx: &ExecCtx, call: Call) -> Result<(), Error> {
    // The actual host resolves this sender directly. Compare it to the Call
    // rather than performing any identity query in session-local execution.
    if ctx.env().sender != Some(Principal::Account(call.input.account)) {
        return Err(Error::new(
            code::UNAUTHORIZED,
            "Town session sender does not match the input account",
        ));
    }
    let joined = call.input.event == Event::Joined;
    let previous = ctx.get(wire::player_key(call.input.account));
    let write = wire::reduce(previous.as_deref(), &call).map_err(error)?;
    if !turns::takes(ctx, &call, true)? {
        return Ok(());
    }
    if let Some((key, value)) = write {
        match value {
            Some(value) => ctx.set(key, value),
            None => ctx.delete(key),
        }
    }
    if joined {
        drop_retired_sequences(ctx);
    }
    Ok(())
}

fn drop_retired_sequences(ctx: &ExecCtx) {
    for entry in ctx.scan(Range::prefix(wire::RETIRED_SEQUENCES)) {
        ctx.delete(entry.key);
    }
}

fn error(error: wire::Error) -> Error {
    let (code, message) = match error {
        wire::Error::InvalidBody => (
            code::INVALID_INPUT,
            "Town intent bytes are malformed or unsupported",
        ),
        wire::Error::InvalidRow => (
            code::CORRUPT,
            "Town player row bytes are malformed or unsupported",
        ),
        wire::Error::WrongRowKey => (
            code::CORRUPT,
            "Town player row is stored under another account's key",
        ),
        wire::Error::Model(model::Error::InvalidState) => {
            (code::CORRUPT, "Town player state is invalid")
        }
        wire::Error::Model(model::Error::WrongAccount) => (
            code::CORRUPT,
            "Town player state belongs to another account",
        ),
        wire::Error::Model(model::Error::InvalidAccount) => {
            (code::INVALID_INPUT, "Town requires a nonzero account")
        }
        wire::Error::Model(model::Error::InvalidVector) => (
            code::INVALID_INPUT,
            "Town vector components must be -1, 0 or 1",
        ),
        wire::Error::Model(model::Error::InvalidFacing) => (
            code::INVALID_INPUT,
            "Town facing must contribute to its movement vector",
        ),
        wire::Error::Model(model::Error::NotJoined) => {
            (code::WRONG_STATE, "Town player has not joined this session")
        }
        wire::Error::Model(model::Error::StaleTick) => (
            code::STALE,
            "Town input tick is older than this player's state",
        ),
    };
    Error::new(code, message)
}
