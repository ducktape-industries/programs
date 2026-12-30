//! The `sessions` trait: a room of a program's own that runs off chain, fast, and settles back. A
//! room program declares its session and asks how it stands; [`turns`] is what each room holds its
//! players' inputs to. The node that leads one speaks to core and to the program itself.
pub mod turns;

use abi::live::Grant;
pub use abi::session::{Declared, Failure};
use abi::session::{INPUT_TRACKS, STATE_TRACK};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{ask, call};
use program::{Error, ExecCtx, ProgramId, QueryCtx, live, not_found, unexpected_reply};

program::within!("sessions");

/// The trait as a view asks it.
pub type Asked = program::within::ByTrait<Op>;

/// How a declared session stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Status {
    pub declared: Declared,
    /// Whether a node leads it now.
    pub is_led: bool,
    /// Whether what ran before is being run again, before it goes on.
    pub is_recovering: bool,
    /// Why no node leads it, where the last one could not run it.
    pub failure: Option<Failure>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// The calling program declares one of its rooms' session, or ends it with `None`.
    Declare {
        room: String,
        declared: Option<Declared>,
    } = 0,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Asked)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// How a program's room stands: nothing where it has no session, or one that ended.
    #[ask(Reply::Session(Option<Status>))]
    Session { program: ProgramId, room: String } = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Session(Option<Status>) = 0,
}

pub trait Sessions {
    fn declare(ctx: &ExecCtx, room: String, declared: Option<Declared>) -> Result<(), Error>;

    fn session(ctx: &QueryCtx, program: ProgramId, room: String) -> Result<Option<Status>, Error>;
}

pub fn take<S: Sessions>(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::Declare { room, declared } => S::declare(ctx, room, declared),
    }
}

pub fn answer<S: Sessions>(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    match query {
        Query::Session { program, room } => S::session(ctx, program, room).map(Reply::Session),
    }
}

/// How a room of the calling program's own stands.
pub fn session(ctx: &QueryCtx, room: &str) -> Result<Option<Status>, Error> {
    let asked = Query::Session {
        program: ctx.env().program.clone(),
        room: room.to_owned(),
    };
    let Reply::Session(status) = ask::<Op>(ctx, &asked)?;
    Ok(status)
}

/// What the node leading a room's session does there, acting as the room's program: publish the
/// session's state and hear every player's inputs.
pub fn leading() -> Grant {
    Grant {
        publish: vec![STATE_TRACK.into()],
        subscribe: vec![format!("{INPUT_TRACKS}/*")],
    }
}

/// Declares `room`'s session, or ends it with `None`, and grants the program's own account, which
/// the leading node acts as, what [`leading`] names in the room.
pub fn declare(
    ctx: &ExecCtx,
    room: impl Into<String>,
    declared: Option<Declared>,
) -> Result<(), Error> {
    let room = room.into();
    let own = own_account(ctx)?;
    match declared {
        Some(_) => live::grant(ctx, &room, Some(own), leading()),
        None => live::revoke(ctx, &room, Some(own)),
    }
    call(ctx, &Op::Declare { room, declared }).map(drop)
}

pub fn own_account(ctx: &QueryCtx) -> Result<u64, Error> {
    use identity_contract::{Query, Reply};
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(role.clone(), &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found(
            "this program holds no account to lead its sessions as",
        )),
        other => Err(unexpected_reply(&role, "Account", &other)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
