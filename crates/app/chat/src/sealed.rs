//! Sealed rooms: a direct room or a members-only room of people whose posts are MLS (RFC 9420)
//! application messages to the room's group, one leaf per reader's device. chat checks the framing
//! and the leaf table (mls-check); each device does the crypto. A room sealed before keeps its wraps.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use mls_groups::{Admits, GROUPS, group_of, person};

use crate::state::{
    MEMBERS, MESSAGE_IDS, MLS_BODIES, ROOM_EPOCHS, SEALED_BODIES, SEALED_READERS, WRAPS, channel,
    message,
};
use crate::{
    AccountNumber, Block, ChannelRow, MlsRow, Op, Principal, SealedRow, WrapRow, dm_peers, rules,
};

pub(crate) use mls_groups::{
    commits, group, key_packages, publish_key_packages, rejoin, sweep, swept_to, welcome,
};

pub(crate) const PEOPLE: Admits = Admits::People;

enum Takes<'a> {
    Any,
    Emoji(&'a str),
    PublicRoomMetadata,
    Never,
}

fn in_room(op: &Op) -> Option<(&str, Takes<'_>)> {
    let (channel_id, takes) = match op {
        Op::SealGroup { channel_id }
        | Op::Rejoin { channel_id }
        | Op::Commit { channel_id, .. }
        | Op::PostMls { channel_id, .. }
        | Op::PostMlsAlsoInChannel { channel_id, .. }
        | Op::RemoveReaction { channel_id, .. }
        | Op::DeleteMessage { channel_id, .. }
        | Op::SetMembership { channel_id, .. }
        | Op::SetChannelArchived { channel_id, .. }
        | Op::Take { channel_id, .. }
        | Op::Release { channel_id, .. }
        | Op::Break { channel_id, .. }
        | Op::PrepareLive { channel_id }
        | Op::Listen { channel_id, .. }
        | Op::SetNotices { channel_id, .. }
        | Op::Watch { channel_id, .. }
        | Op::ChooseForMany { channel_id, .. }
        | Op::SaveMessage { channel_id, .. }
        | Op::DismissAsk { channel_id, .. }
        | Op::CloseAsk { channel_id, .. }
        | Op::Join { channel_id, .. } => (channel_id, Takes::Any),
        Op::AddReaction {
            channel_id, emoji, ..
        } => (channel_id, Takes::Emoji(emoji)),
        Op::SetChannelMeta { channel_id, .. }
        | Op::RemoveChannelMeta { channel_id, .. }
        | Op::RenameChannel { channel_id, .. } => (channel_id, Takes::PublicRoomMetadata),
        Op::PostMessage { channel_id, .. }
        | Op::Post { channel_id, .. }
        | Op::PostAlsoInChannel { channel_id, .. }
        | Op::EditMessage { channel_id, .. }
        | Op::Notify { channel_id, .. }
        | Op::NotifyWith { channel_id, .. }
        | Op::SetPostPolicy { channel_id, .. }
        | Op::Link { channel_id, .. }
        | Op::FromPeer { channel_id, .. } => (channel_id, Takes::Never),
        Op::CreateChannel { .. }
        | Op::CreateChannelWithMeta { .. }
        | Op::CreateDmChannel { .. }
        | Op::CreateForeignDm { .. }
        | Op::AdoptOwners { .. }
        | Op::WatchPlaces { .. }
        | Op::IndexText { .. }
        | Op::PublishKeyPackages { .. }
        | Op::Sweep { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Migrate { .. }
        | Op::FillPostedIn { .. }
        | Op::FoldReactions { .. }
        | Op::CountReplies { .. }
        | Op::FillAnswered { .. }
        | Op::SetRoomNames { .. }
        | Op::CreateChannelInviting { .. }
        | Op::JoinEveryone { .. }
        | Op::UnjoinUninvolved { .. }
        | Op::UnjoinRevoked { .. }
        | Op::Delivered { .. }
        | Op::Pond { .. } => return None,
    };
    Some((channel_id.as_str(), takes))
}

pub(crate) fn admitted(ctx: &QueryCtx, op: &Op) -> Result<(), Error> {
    let Some((channel_id, takes)) = in_room(op) else {
        return Ok(());
    };
    if !is_sealed(ctx, channel_id) {
        return Ok(());
    }
    match takes {
        Takes::Any => Ok(()),
        Takes::Emoji(emoji) => match crate::emoji::fully_qualified(emoji) {
            true => Ok(()),
            false => Err(invalid(
                "a reaction in a sealed room is one fully-qualified emoji",
            )),
        },
        Takes::PublicRoomMetadata if !crate::is_direct(channel_id) => Ok(()),
        Takes::PublicRoomMetadata | Takes::Never => Err(wrong_state(format!(
            "{channel_id} is sealed: it takes sealed posts, ops that carry no text, and a group's public name and meta"
        ))),
    }
}

pub(crate) fn is_sealed(ctx: &QueryCtx, channel_id: &str) -> bool {
    let id = channel_id.to_owned();
    GROUPS.has(ctx, &id) || ROOM_EPOCHS.has(ctx, &id)
}

fn readers(ctx: &QueryCtx, room: &ChannelRow) -> Result<Vec<Principal>, Error> {
    if let Some((a, b)) = dm_peers(&room.id) {
        return Ok(vec![Principal::Account(a), Principal::Account(b)]);
    }
    if !room.members_only() {
        return Err(invalid(format!(
            "{} is open to every poster, so its readers are anyone: only a direct room or a members-only room is sealed",
            room.id
        )));
    }
    let mut readers = vec![room.owner.clone()];
    for (_, seat) in MEMBERS.scan(ctx, MEMBERS.prefix_of(&room.id))? {
        if !readers.contains(&seat.principal) {
            readers.push(seat.principal);
        }
    }
    Ok(readers)
}

fn reader_account(ctx: &QueryCtx, principal: &Principal) -> Result<AccountNumber, Error> {
    match principal {
        Principal::Account(account) => Ok(*account),
        other => Err(unauthorized(format!(
            "{} is no person: a sealed room's readers are people",
            rules::handle(ctx, other)
        ))),
    }
}

fn people(ctx: &QueryCtx, room: &ChannelRow) -> Result<Vec<AccountNumber>, Error> {
    let mut accounts = Vec::new();
    for principal in readers(ctx, room)? {
        let account = reader_account(ctx, &principal)?;
        person(ctx, account)?;
        accounts.push(account);
    }
    Ok(accounts)
}

fn reader_accounts(ctx: &QueryCtx, room: &ChannelRow) -> Result<BTreeSet<AccountNumber>, Error> {
    let readers = readers(ctx, room)?;
    Ok(readers
        .iter()
        .filter_map(|principal| match principal {
            Principal::Account(account) => Some(*account),
            _ => None,
        })
        .collect())
}

pub(crate) fn seated(ctx: &ExecCtx, channel_id: &str, principal: &Principal) -> Result<(), Error> {
    let is_sealed_group = is_sealed(ctx, channel_id) && dm_peers(channel_id).is_none();
    if !is_sealed_group {
        return Ok(());
    }
    let account = reader_account(ctx, principal)?;
    person(ctx, account)?;
    let key = (account, channel_id.to_owned());
    if SEALED_READERS.has(ctx, &key) {
        return Ok(());
    }
    SEALED_READERS.insert(ctx, &key);
    mls_groups::seat(ctx, channel_id, account)
}

pub(crate) fn unseated(
    ctx: &ExecCtx,
    room: &ChannelRow,
    principal: &Principal,
) -> Result<(), Error> {
    let Principal::Account(account) = principal else {
        return Ok(());
    };
    let key = (*account, room.id.clone());
    let still_owns = room.owner == *principal;
    let stops_reading = SEALED_READERS.has(ctx, &key) && !still_owns;
    if !stops_reading {
        return Ok(());
    }
    SEALED_READERS.remove(ctx, &key);
    mls_groups::unseat(ctx, &room.id, *account)
}

pub(crate) fn seal_group(ctx: &ExecCtx, sender: &Principal, channel_id: &str) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    rules::writable(ctx, &room, sender)?;
    let group_id = crate::group_id(&ctx.env().chain_id, &room.id);
    let accounts = mls_groups::found(ctx, &room.id, group_id, || people(ctx, &room))?;
    let sealer = ctx.sender_account()?;
    for account in accounts.iter().filter(|account| **account != sealer) {
        mls_groups::seat(ctx, &room.id, *account)?;
    }
    if dm_peers(&room.id).is_none() {
        for account in accounts {
            SEALED_READERS.insert(ctx, &(account, room.id.clone()));
        }
    }
    crate::live::refresh(ctx, &room.id)
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    bytes: Vec<u8>,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    rules::writable(ctx, &room, sender)?;
    let readers = || reader_accounts(ctx, &room);
    mls_groups::commit(ctx, &room.id, readers, PEOPLE, bytes, welcome)
}

pub(crate) fn post_mls(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    thread: Option<u64>,
    mls_message: Vec<u8>,
    in_channel: bool,
) -> Result<(), Error> {
    ctx.sender_account()?;
    let group = group_of(ctx, &channel_id)?;
    if group.behind {
        return Err(wrong_state(format!(
            "commit first: {channel_id}'s readers or a device of its group moved since its last commit"
        )));
    }
    let device = ctx.env().signer()?;
    if !mls_groups::holds_leaf(ctx, &device, &channel_id) {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {channel_id}'s group: post from a device a commit added"
        )));
    }
    let (swept, head) = swept_to(ctx)?;
    if swept < head {
        return Err(wrong_state(format!(
            "sweep first: chat has swept identity's removal log to {swept} of {head}"
        )));
    }
    let read = mls_check::application(&mls_message)
        .map_err(|refused| invalid(format!("the post is no MLS application message: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the post is for another group than {channel_id}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{channel_id} is at epoch {}, not {}: encrypt at the current epoch",
            group.epoch, read.epoch
        )));
    }
    let blocks = vec![Block::paragraph(crate::SEALED)];
    crate::ops::write_placed(
        ctx,
        sender,
        channel_id.clone(),
        message_id.clone(),
        blocks,
        thread,
        in_channel,
    )?;
    let Some((_, seq)) = MESSAGE_IDS.get(ctx, &message_id)? else {
        return Err(wrong_state(format!("{message_id} was not written")));
    };
    MLS_BODIES.put(ctx, &(channel_id, seq), &mls_message);
    Ok(())
}

pub(crate) fn mls_sealed(
    ctx: &QueryCtx,
    channel_id: &str,
    after: u64,
    limit: u32,
) -> Result<Vec<MlsRow>, Error> {
    let id = channel_id.to_owned();
    let mut range = MLS_BODIES.prefix_of(&id);
    range.start = MLS_BODIES.key(&(id, after.saturating_add(1)));
    let range = range.limit(u64::from(limit.max(1)));
    let mut rows = Vec::new();
    for ((_, seq), mls_message) in MLS_BODIES.scan(ctx, range)? {
        let row = message(ctx, channel_id, seq)?;
        let epoch = mls_check::application(&mls_message).map_or(0, |read| read.epoch);
        rows.push(MlsRow {
            seq,
            message_id: row.message_id,
            author: row.author,
            epoch,
            message: mls_message,
        });
    }
    Ok(rows)
}

pub(crate) fn sealing(ctx: &QueryCtx, channel_ids: &[String]) -> Result<Vec<(String, u64)>, Error> {
    let mut sealed = Vec::new();
    for id in channel_ids {
        if let Some(epoch) = ROOM_EPOCHS.get(ctx, id)? {
            sealed.push((id.clone(), epoch));
        }
    }
    Ok(sealed)
}

pub(crate) fn wraps(
    ctx: &QueryCtx,
    channel_id: &str,
    devices: &[[u8; 32]],
) -> Result<Vec<WrapRow>, Error> {
    let mut rows = Vec::new();
    for device in devices {
        let at = WRAPS.prefix_of(&(channel_id.to_owned(), *device));
        for ((_, device, epoch), wrapping) in WRAPS.scan(ctx, at)? {
            rows.push(WrapRow {
                device,
                epoch,
                wrapped: wrapping.wrapped,
                unopenable: wrapping.unopenable,
            });
        }
    }
    Ok(rows)
}

pub(crate) fn sealed(
    ctx: &QueryCtx,
    channel_id: &str,
    seqs: &[u64],
) -> Result<Vec<SealedRow>, Error> {
    let mut rows = Vec::new();
    for &seq in seqs {
        let Some(body) = SEALED_BODIES.get(ctx, &(channel_id.to_owned(), seq))? else {
            continue;
        };
        let row = message(ctx, channel_id, seq)?;
        rows.push(SealedRow {
            seq,
            message_id: row.message_id,
            author: row.author,
            epoch: body.epoch,
            nonce: body.nonce,
            ct: body.ct,
        });
    }
    Ok(rows)
}
