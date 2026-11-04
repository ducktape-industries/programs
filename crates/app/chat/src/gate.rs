//! What each chat op needs of the access program, and who owns each key: a channel by whoever
//! opened it, a message (`<channel>/<seq>`) by its author, a user of another network too; only
//! the owner writes it unless the owner lists others, and a channel's owner deletes its messages.
use ::program::{Error, Need, Ownership, Party, Principal, QueryCtx, Resource};

use crate::Op;
use crate::state::{CHANNELS, stored};

pub fn message_key(channel_id: &str, seq: u64) -> String {
    format!("{channel_id}/{seq}")
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::RenameChannel { channel_id, .. }
        | Op::SetChannelArchived { channel_id, .. }
        | Op::SetChannelMeta { channel_id, .. }
        | Op::RemoveChannelMeta { channel_id, .. }
        | Op::Break { channel_id, .. }
        | Op::SetPostPolicy { channel_id, .. }
        | Op::Link { channel_id, .. } => vec![Need::write(channel_id.clone())],
        Op::SetMembership {
            channel_id, member, ..
        } => match CHANNELS.get(ctx, channel_id)? {
            Some(room) if crate::rules::seats_by_anyone(&room, *member) => Vec::new(),
            _ => vec![Need::write(channel_id.clone())],
        },
        Op::FromPeer { channel_id, write } => crate::linked::needs(ctx, channel_id, write)?,
        Op::EditMessage {
            channel_id, seq, ..
        } => vec![Need::write(message_key(channel_id, *seq))],
        Op::DeleteMessage { channel_id, seq } => vec![Need::delete(message_key(channel_id, *seq))],
        Op::WithdrawKeyRequest {
            channel_id,
            request,
            ..
        } => vec![Need::write(message_key(channel_id, *request))],
        Op::CreateChannel { .. }
        | Op::CreateChannelWithMeta { .. }
        | Op::CreateDmChannel { .. }
        | Op::CreateForeignDm { .. }
        | Op::PostMessage { .. }
        | Op::PostAlsoInChannel { .. }
        | Op::Post { .. }
        | Op::AddReaction { .. }
        | Op::RemoveReaction { .. }
        | Op::Listen { .. }
        | Op::SetNotices { .. }
        | Op::AdoptOwners { .. }
        | Op::Watch { .. }
        | Op::ChooseForMany { .. }
        | Op::Notify { .. }
        | Op::NotifyWith { .. }
        | Op::Take { .. }
        | Op::Release { .. }
        | Op::WatchPlaces { .. }
        | Op::PublishDeviceKey { .. }
        | Op::RetireDeviceKey { .. }
        | Op::Seal { .. }
        | Op::PostSealed { .. }
        | Op::PostSealedAlsoInChannel { .. }
        | Op::Rekey { .. }
        | Op::Wrap { .. }
        | Op::Unopenable { .. }
        | Op::PrepareLive { .. }
        | Op::IndexText { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Migrate { .. }
        | Op::FillPostedIn { .. }
        | Op::FoldReactions { .. }
        | Op::CountReplies { .. }
        | Op::FillAnswered { .. }
        | Op::SetRoomNames { .. }
        | Op::SaveMessage { .. }
        | Op::Join { .. }
        | Op::CreateChannelInviting { .. }
        | Op::JoinEveryone { .. }
        | Op::UnjoinUninvolved { .. }
        | Op::UnjoinRevoked { .. }
        | Op::RequestKey { .. }
        | Op::AnswerKey { .. } => Vec::new(),
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let owner = match key.split_once('/') {
        None => CHANNELS
            .get(ctx, &key.to_owned())?
            .map(|channel| channel.owner),
        Some((channel_id, seq)) => match seq.parse::<u64>() {
            Ok(seq) => author(ctx, channel_id, seq)?,
            Err(_) => None,
        },
    };
    let owner = owner.and_then(|owner| match owner {
        Principal::Account(number) => Some(Party::Account(number)),
        Principal::Foreign(foreign) => Some(Party::Foreign(foreign.into())),
        Principal::Root => None,
    });
    Ok(Resource {
        owner,
        default: Some(Ownership::Owner),
    })
}

fn author(ctx: &QueryCtx, channel_id: &str, seq: u64) -> Result<Option<Principal>, Error> {
    Ok(stored(ctx, &(channel_id.to_owned(), seq))?.map(|row| row.author))
}
