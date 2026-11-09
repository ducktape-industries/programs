//! Sessions: a room's program run off chain by a member node, one call to
//! [`Program::session`](crate::Program::session) per player input, each period committed to the
//! sessions role ([`abi::session`]). A program declares a room's session with [`declare`]; a
//! player's view signs each input with `key.sign` under [`INPUT_PURPOSE`] and publishes it on its
//! own input track ([`input_track`]).
pub use abi::session::*;

use abi::role::identity;

use crate::live::{self, Grant};
use crate::{Error, ExecCtx, unexpected_reply};

/// What the node leading a room's session does there, acting as the room's program: publish the
/// session's state and hear every player's inputs.
pub fn leading() -> Grant {
    Grant {
        publish: vec![STATE_TRACK.into()],
        subscribe: vec![format!("{INPUT_TRACKS}/*")],
    }
}

/// Declares `room`'s session to the sessions role, or ends it with `None`, and grants the
/// program's own account, which the leading node acts as, what [`leading`] names in the room.
pub fn declare(
    ctx: &ExecCtx,
    room: impl Into<String>,
    declared: Option<Declared>,
) -> Result<(), Error> {
    let room = room.into();
    let role = ctx.env().role(abi::role::SESSIONS)?.clone();
    let own = own_account(ctx)?;
    match declared {
        Some(_) => live::grant(ctx, &room, Some(own), leading()),
        None => live::revoke(ctx, &room, Some(own)),
    }
    ctx.emit(role, &Op::Declare { room, declared }, crate::Reply::None);
    Ok(())
}

pub fn own_account(ctx: &ExecCtx) -> Result<u64, Error> {
    let role = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::OfProgram(ctx.env().program.clone());
    match ctx.query::<identity::Query, identity::Reply>(role.clone(), &asked)? {
        identity::Reply::Account(Some(account)) => Ok(account),
        identity::Reply::Account(None) => Err(crate::not_found(
            "this program holds no account to lead its sessions as",
        )),
        other => Err(unexpected_reply(&role, "Account", &other)),
    }
}
