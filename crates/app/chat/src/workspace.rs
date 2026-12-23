//! What chat tells the program filling the hierarchy role: each room made is registered, for
//! everyone or, a direct room, for its two seats alone, and the rooms made before are registered a
//! page at a time.
use ::program::{Error, ExecCtx, QueryCtx};
use hierarchy_contract::{Op, Registration};

use crate::state::{CHANNELS, MEMBERS};
use crate::{PageRequest, Principal, is_direct};

fn registration(ctx: &QueryCtx, room: &str) -> Result<Option<Registration>, Error> {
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
    Ok(Some(Registration {
        address,
        members,
        under: None,
    }))
}

fn tell(ctx: &ExecCtx, resources: Vec<Registration>) {
    if resources.is_empty() {
        return;
    }
    hierarchy_contract::tell_the_workspace(ctx, &Op::Register { resources });
}

pub(crate) fn made(ctx: &ExecCtx, room: &str) -> Result<(), Error> {
    let resources = registration(ctx, room)?.into_iter().collect();
    tell(ctx, resources);
    Ok(())
}

pub(crate) fn registers_all(ctx: &ExecCtx) {
    hierarchy_contract::tell_the_workspace(ctx, &Op::RegistersAll);
}

pub(crate) fn register_existing_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = CHANNELS.range(ctx, &list)?;
    let mut resources = Vec::new();
    for (room, _) in &walked.items {
        resources.extend(registration(ctx, room)?);
    }
    tell(ctx, resources);
    if walked.next.is_none() {
        registers_all(ctx);
    }
    Ok(walked.next)
}

pub(crate) fn register_existing(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let answered = register_existing_page(ctx, list)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}
