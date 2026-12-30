//! What an op an agent's own tool call sends says, and where.
use ::program::{AccountNumber, Error, QueryCtx};
use conversations_contract::{Op, PROGRAM};
use messaging_trait::{Address, Block, Resource, parse_message};

use super::Write;

pub(crate) struct Saying {
    pub(crate) at: Address,
    pub(crate) blocks: Vec<Block>,
}

pub(crate) fn saying(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Option<Saying>, Error> {
    if !ctx.same_program(target, PROGRAM)? {
        return Ok(None);
    }
    let Ok(op) = abi::decode::<Op>(payload) else {
        return Ok(None);
    };
    let (at, blocks) = match op {
        Op::Post { at, blocks, .. } => (at, blocks),
        Op::PostText { at, text, .. } => (at, parse_message(&text)),
        Op::Notify { at, text, .. } => (at, parse_message(&text.unwrap_or_default())),
        _ => return Ok(None),
    };
    let at = crate::place_names::address(ctx, at)?;
    Ok(Some(Saying { at, blocks }))
}

pub(crate) fn said_first(ctx: &QueryCtx, writes: &[Write]) -> Result<Option<Saying>, Error> {
    for write in writes {
        if let Some(said) = saying(ctx, &write.target, &write.payload)? {
            return Ok(Some(said));
        }
    }
    Ok(None)
}

/// The ids of the messages it posts.
pub(crate) fn posts_in(ctx: &QueryCtx, writes: &[Write]) -> Result<Vec<String>, Error> {
    let mut posts = Vec::new();
    for write in writes {
        posts.extend(posted_by(ctx, &write.target, &write.payload)?);
    }
    Ok(posts)
}

/// The id of the message an op posts.
pub(crate) fn posted_by(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Option<String>, Error> {
    if !ctx.same_program(target, PROGRAM)? {
        return Ok(None);
    }
    Ok(match abi::decode::<Op>(payload) {
        Ok(
            Op::Post { message_id, .. }
            | Op::PostText { message_id, .. }
            | Op::Notify { message_id, .. },
        ) => Some(message_id),
        Ok(_) | Err(_) => None,
    })
}

/// The place an op writes in: its room, the thread, and whether it says something there.
pub(crate) fn written_in(
    ctx: &QueryCtx,
    agent: AccountNumber,
    write: &Write,
) -> Result<Option<(String, Option<u64>, bool)>, Error> {
    if ctx.same_program(&write.target, PROGRAM)? {
        return room_written(ctx, agent, &write.payload);
    }
    if !ctx.same_program(&write.target, &ctx.env().program)? {
        return Ok(None);
    }
    let Ok(op) = abi::decode::<crate::Op>(&write.payload) else {
        return Ok(None);
    };
    match op.books() {
        Some((target, payload)) if ctx.same_program(target, PROGRAM)? => {
            room_written(ctx, agent, payload)
        }
        Some(_) | None => Ok(None),
    }
}

fn said_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: Resource,
    seq: u64,
) -> Result<Address, Error> {
    let resource = crate::place_names::resource(ctx, resource)?;
    let said = crate::messages::said_at(ctx, agent, &resource, seq);
    Ok(said.map_or_else(
        || Address::of(resource),
        |said| crate::rooms::address(&said),
    ))
}

fn room_written(
    ctx: &QueryCtx,
    agent: AccountNumber,
    payload: &[u8],
) -> Result<Option<(String, Option<u64>, bool)>, Error> {
    let Ok(op) = abi::decode::<Op>(payload) else {
        return Ok(None);
    };
    let written = match op {
        Op::Post { at, .. } | Op::PostText { at, .. } | Op::PostMls { at, .. } => {
            let thread = at.thread();
            Some((at, thread, true))
        }
        Op::Edit { resource, seq, .. }
        | Op::EditOver { resource, seq, .. }
        | Op::Delete { resource, seq } => {
            Some((said_at(ctx, agent, resource, seq)?, Some(seq), true))
        }
        Op::Notify { at, .. } => Some((at, None, false)),
        Op::React { resource, seq, .. } => Some((said_at(ctx, agent, resource, seq)?, None, false)),
        Op::Listen { resource, .. }
        | Op::SetNotices { resource, .. }
        | Op::ChooseForMany { resource, .. }
        | Op::Watch { resource, .. } => Some((Address::of(resource), None, false)),
        _ => None,
    };
    let Some((at, thread, posts)) = written else {
        return Ok(None);
    };
    let at = crate::place_names::address(ctx, at)?;
    Ok(Some((crate::rooms::of(&at), thread, posts)))
}
