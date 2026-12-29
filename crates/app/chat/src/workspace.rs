//! What chat tells the program filling the hierarchy role: each room made is registered, for
//! everyone and with who makes it or, a direct room, for its two seats alone. It is told of again as it
//! is archived or opened again, and the rooms made before are registered a page at a time, with nobody
//! as their maker, so that moves none.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use hierarchy_trait::Made;

use crate::state::{CHANNELS, MEMBERS};
use crate::{PageRequest, Principal, is_direct};

fn telling(ctx: &QueryCtx, room: &str, by: Option<AccountNumber>) -> Result<Option<Made>, Error> {
    let Some(address) = ducklink::path(&ctx.env().program, &[room]) else {
        return Ok(None);
    };
    let room = room.to_owned();
    let members = match is_direct(&room) {
        false => Vec::new(),
        true => (MEMBERS.scan(ctx, MEMBERS.prefix_of(&room))?.into_iter())
            .filter_map(|((_, seat), _)| match seat {
                Principal::Account(account) => Some(account),
                Principal::Root => None,
            })
            .collect(),
    };
    Ok(Some(Made {
        address,
        members,
        under: None,
        by,
    }))
}

pub(crate) fn made(ctx: &ExecCtx, room: &str, owner: &Principal) -> Result<(), Error> {
    let made = telling(ctx, room, owner.account())?;
    hierarchy_trait::made(ctx, made.into_iter().collect());
    Ok(())
}

/// Whoever keeps the hierarchy asks how the room stands now.
pub(crate) fn tell_again(ctx: &ExecCtx, room: &str) -> Result<(), Error> {
    hierarchy_trait::made(ctx, telling(ctx, room, None)?.into_iter().collect());
    Ok(())
}

pub(crate) fn register_existing_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = CHANNELS.range(ctx, &list)?;
    let mut rooms = Vec::new();
    for (room, _) in &walked.items {
        rooms.extend(telling(ctx, room, None)?);
    }
    hierarchy_trait::made(ctx, rooms);
    if walked.next.is_none() {
        hierarchy_trait::told_all(ctx);
    }
    Ok(walked.next)
}
