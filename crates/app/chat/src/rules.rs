//! The checks an op passes before it writes. Each refuses with the reason a
//! view can act on (`program::refuse`); none writes.
use ::program::{AccountNumber, Error, Origin, Principal, QueryCtx, invalid, unauthorized};

use resource_trait::{Leaves, Removal};

use crate::state::room;
use crate::{ChannelRow, Op, is_direct};

pub(crate) fn id(what: &str, id: &str) -> Result<(), Error> {
    if id.is_empty() {
        return Err(invalid(format!(
            "{what} is empty: give it a word or two joined by '-', like design-review"
        )));
    }
    if id.contains('/') {
        return Err(invalid(format!(
            "{what} holds a '/': write it without one, like design-review, for a '/' groups rooms in their names alone"
        )));
    }
    Ok(())
}

/// A room is never deleted: its owner archives it, and what was said there stays to be read.
pub(crate) fn removal(
    ctx: &QueryCtx,
    tail: &[String],
    by: AccountNumber,
) -> Result<Option<Removal>, Error> {
    let [channel_id] = tail else {
        return Ok(None);
    };
    let Some(row) = room(ctx, channel_id)? else {
        return Ok(None);
    };
    if row.archived || is_direct(channel_id) {
        return Ok(None);
    }
    let archived = Op::SetChannelArchived {
        channel_id: channel_id.clone(),
        archived: true,
    };
    Ok((row.owner == Principal::Account(by)).then(|| Removal {
        op: abi::encode(&archived),
        leaves: Leaves::Itself,
    }))
}

pub(crate) fn seats_by_anyone(channel: &ChannelRow, member: bool) -> bool {
    member && !channel.members_only()
}

pub(crate) fn namespace(id: &str, ctx: &QueryCtx) -> Result<(), Error> {
    let Some(prefix) = crate::namespace::program(id) else {
        return Ok(());
    };
    let allowed = match &ctx.env().origin {
        Origin::Program(program) => {
            let is_its = |id: &String| prefix == ::program::slug(id);
            is_its(program) || ctx.ids_of(program)?.iter().any(is_its)
        }
        Origin::Root => true,
        Origin::Signed(_) => false,
    };
    if !allowed {
        return Err(unauthorized(
            "colon ids belong to their program namespace: use your program namespace or an id without a colon",
        ));
    }
    Ok(())
}

pub(crate) fn channel_id(channel_id: &str, ctx: &QueryCtx) -> Result<(), Error> {
    id("channel_id", channel_id)?;
    namespace(channel_id, ctx)?;
    if is_direct(channel_id) {
        return Err(unauthorized(
            "dm ids open only through CreateDmChannel or CreateForeignDm",
        ));
    }
    if crate::pond_link(channel_id).is_some() {
        return Err(unauthorized(
            "pond@<link> ids open only through OpenPond, as that link's pond room",
        ));
    }
    Ok(())
}

pub(crate) fn name(name: &str) -> Result<(), Error> {
    if name.trim().is_empty() {
        return Err(invalid(
            "a room's name is not blank: say in a word or two what it is for",
        ));
    }
    Ok(())
}

pub(crate) fn not_dm(channel: &ChannelRow) -> Result<(), Error> {
    if is_direct(&channel.id) {
        return Err(unauthorized(format!(
            "{} is the direct room of its two people, and neither renames, closes or reshapes it. If another room was meant, RoomsNamed finds it by its name; what a direct room lacks, a channel of its own has (CreateChannelInviting)",
            channel.id
        )));
    }
    Ok(())
}
