//! What this network decides about another by that network's id, which stands before a link to it is
//! open, and what becomes of one nobody here decided about: the door.
use ::program::{Error, ExecCtx, invalid};

use super::{allowing, asking, closing, connecting, link, open_links, reaching, start_of, steward};
use crate::connect::refused_key;
use crate::queries::{name_of_network, position};
use crate::state::{POSITION, REFUSED, written_now};
use crate::{Decision, Door, Greeting, LinkId, NetworkId, Position, Welcome};

pub(crate) fn decide(ctx: &ExecCtx, network: NetworkId, decision: Decision) -> Result<(), Error> {
    steward(ctx)?;
    match decision {
        Decision::Take { role, welcome } => allowing::take(ctx, network, role, welcome),
        Decision::StopTaking { role } => allowing::stop_taking(ctx, network, &role),
        Decision::Part => part(
            ctx,
            network,
            "this network parted from it before a link was open",
        ),
    }
}

/// Every link to a network closes, and nothing said about it stands: it is a stranger again.
fn part(ctx: &ExecCtx, network: NetworkId, why: &str) -> Result<(), Error> {
    reaching::give_up(ctx, network, why)?;
    connecting::give_up(ctx, network, why)?;
    for id in open_links(ctx, network)? {
        closing::shut(ctx, id, link(ctx, id)?)?;
    }
    asking::dropped(ctx, network)?;
    allowing::forget(ctx, network)?;
    REFUSED.remove(ctx, &network);
    crate::state::WRITTEN_AT.remove(ctx, &refused_key(&network));
    Ok(())
}

pub(crate) fn refuse(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    steward(ctx)?;
    if network == crate::queries::home(ctx)? {
        return Err(invalid("this is the id of this network itself"));
    }
    kept_out(ctx, network)
}

pub(super) fn kept_out(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    let name = name_of_network(ctx, &network)?;
    part(ctx, network, "this network keeps it out")?;
    REFUSED.put(ctx, &network, &name);
    written_now(ctx, refused_key(&network));
    Ok(())
}

pub(crate) fn set_door(ctx: &ExecCtx, door: Position) -> Result<(), Error> {
    steward(ctx)?;
    stands(ctx, door)
}

/// The door as builds from before `SetDoor` say it, where nobody is ever asked.
pub(crate) fn older_door(ctx: &ExecCtx, door: Option<Door>) -> Result<(), Error> {
    set_door(ctx, opened_as(door))
}

pub(crate) fn open_door(
    ctx: &ExecCtx,
    roles: Vec<String>,
    greeting: Option<Greeting>,
) -> Result<(), Error> {
    set_door(ctx, Position::Open { roles, greeting })
}

/// A door as an earlier build kept it: its greeting stands without the link it ends in.
pub(crate) fn opened_as(door: Option<Door>) -> Position {
    let Some(Door { roles, welcome }) = door else {
        return Position::Shut;
    };
    let nobody_yet = abi::encode(&LinkId::default());
    let greeting = welcome.map(|Welcome { role, op }| Greeting {
        role,
        op: [op, nobody_yet].concat(),
    });
    Position::Open { roles, greeting }
}

pub(super) fn stands(ctx: &ExecCtx, door: Position) -> Result<(), Error> {
    allowing::linking(ctx)?;
    let door = match door {
        Position::Open {
            mut roles,
            greeting,
        } => {
            greeting.as_ref().map(start_of).transpose()?;
            roles.sort();
            roles.dedup();
            Position::Open { roles, greeting }
        }
        shut_or_ask => shut_or_ask,
    };
    if door == position(ctx)? {
        return Ok(());
    }
    POSITION.put(ctx, &door);
    asking::door_moved(ctx, &door)
}
