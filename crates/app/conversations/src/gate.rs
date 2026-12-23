//! What each conversations op needs of the access program, and who owns each key: a message
//! (`<root key>/<seq>`) by its author, a user of another network too; only the author writes it
//! unless the author lists others.
use ::program::{Error, Need, Ownership, Party, Principal, QueryCtx, Resource};

use crate::Op;
use crate::state::stored;

pub fn message_key(root_key: &str, seq: u64) -> String {
    format!("{root_key}/{seq}")
}

fn from_its_program(ctx: &QueryCtx, resource: &crate::Resource) -> Result<bool, Error> {
    ctx.sent_by_program(&resource.program)
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    Ok(match op {
        Op::Edit { resource, seq, .. } => {
            vec![Need::write(message_key(&resource.key(), *seq))]
        }
        Op::Delete { resource, seq } if !from_its_program(ctx, resource)? => {
            vec![Need::delete(message_key(&resource.key(), *seq))]
        }
        Op::Post { .. }
        | Op::PostText { .. }
        | Op::Notify { .. }
        | Op::Delete { .. }
        | Op::React { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Save { .. }
        | Op::Listen { .. }
        | Op::SetNotices { .. }
        | Op::Watch { .. }
        | Op::ChooseForMany { .. }
        | Op::Follow { .. }
        | Op::Take { .. }
        | Op::Release { .. }
        | Op::Break { .. }
        | Op::WatchPlaces { .. }
        | Op::WatchPosts { .. }
        | Op::PublishKeyPackages { .. }
        | Op::SealGroup { .. }
        | Op::RestartGroup { .. }
        | Op::Commit { .. }
        | Op::Enter { .. }
        | Op::OpenDoor { .. }
        | Op::PostMls { .. }
        | Op::PostAccountMls { .. }
        | Op::Rejoin { .. }
        | Op::Sweep { .. }
        | Op::PrepareLive { .. }
        | Op::Register { .. }
        | Op::RegisterHearing { .. }
        | Op::RegisterMembers { .. }
        | Op::RegisterNaming { .. }
        | Op::RegisterWritten { .. }
        | Op::RegisterPartLabel { .. }
        | Op::RegisterPlaceOf { .. }
        | Op::RegisterLinkPlace { .. }
        | Op::Switch { .. }
        | Op::Retell { .. }
        | Op::Relay { .. }
        | Op::Migrate { .. }
        | Op::FillDiscussions { .. }
        | Op::Move { .. }
        | Op::SealDevices { .. }
        | Op::CommitDevices { .. }
        | Op::Archive { .. }
        | Op::ArchiveAt { .. }
        | Op::AccountKey { .. }
        | Op::PublishAccountKeyPackages { .. }
        | Op::RetireTurns { .. }
        | Op::IndexSeats { .. }
        | Op::CarryOn
        | Op::IndexThreadLinks { .. } => Vec::new(),
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let owner = match key.rsplit_once('/') {
        Some((root_key, seq)) => match seq.parse::<u64>() {
            Ok(seq) => stored(ctx, &(root_key.to_owned(), seq))?.map(|row| row.author),
            Err(_) => None,
        },
        None => None,
    };
    let owner = owner.and_then(|owner| match owner {
        Principal::Account(number) => Some(Party::Account(number)),
        Principal::Root => None,
    });
    Ok(Resource {
        owner,
        default: Some(Ownership::Owner),
    })
}
