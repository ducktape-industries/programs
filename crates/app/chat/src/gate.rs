//! What each chat op needs of the access program, and who owns each key: a channel by whoever
//! opened it or was handed it, and only its owner writes it unless the owner lists others.
use ::program::{Error, Need, Ownership, Party, Principal, QueryCtx, Resource};

use crate::Op;
use crate::state::room;

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::RenameChannel { channel_id, .. }
        | Op::SetChannelArchived { channel_id, .. }
        | Op::SetChannelMeta { channel_id, .. }
        | Op::RemoveChannelMeta { channel_id, .. }
        | Op::SetChannelMetaOver { channel_id, .. }
        | Op::SetPostPolicy { channel_id, .. }
        | Op::Link { channel_id, .. }
        | Op::DeleteMessage { channel_id, .. } => vec![Need::write(channel_id.clone())],
        Op::SetMembership {
            channel_id, member, ..
        } => match room(ctx, channel_id)? {
            Some(room) if crate::rules::seats_by_anyone(&room, *member) => Vec::new(),
            _ => vec![Need::write(channel_id.clone())],
        },
        Op::CreateChannel { .. }
        | Op::CreateChannelWithMeta { .. }
        | Op::CreateDmChannel { .. }
        | Op::CreateForeignDm { .. }
        | Op::FromPeer { .. }
        | Op::AdoptOwners { .. }
        | Op::Join { .. }
        | Op::CreateChannelInviting { .. }
        | Op::JoinEveryone { .. }
        | Op::UnjoinRevoked { .. }
        | Op::Delivered { .. }
        | Op::SeatsDelivered { .. }
        | Op::Pond { .. }
        | Op::OpenPond { .. }
        | Op::CarryOn
        | Op::RegisterExisting { .. }
        | Op::NoteOpened { .. }
        | Op::Told(_)
        | Op::Written(_)
        | Op::Discuss
        | Op::Handed { .. }
        | Op::Fetched { .. }
        | Op::WriteDelivered { .. }
        | Op::WithdrawOffers { .. }
        | Op::SetNewcomersRoom { .. }
        | Op::Announced(_)
        | Op::Transferred { .. }
        | Op::News(_)
        | Op::NewsDelivered { .. } => Vec::new(),
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let owner = room(ctx, &key.to_owned())?.and_then(|room| match room.owner {
        Principal::Account(number) => Some(Party::Account(number)),
        Principal::Root => None,
    });
    Ok(Resource {
        owner,
        default: Some(Ownership::Owner),
    })
}
