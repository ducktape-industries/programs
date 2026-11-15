//! Sealed rooms: a direct room or a members-only room of people whose posts are MLS (RFC 9420)
//! application messages to the room's group, one leaf per reader's device. chat checks the framing
//! and the leaf table (mls-check); each device does the crypto. A room sealed before keeps its wraps.
use std::collections::BTreeSet;

use ::program::{
    Error, ExecCtx, QueryCtx, code, invalid, unauthorized, unexpected_reply, wrong_state,
};
use abi::role::identity as role;
use sha2::{Digest, Sha256};

use crate::state::{
    COMMITS, DEVICE_KEY_PACKAGES, DEVICE_ROOMS, GROUPS, KEY_PACKAGES, KeyPackageRow, MEMBERS,
    MESSAGE_IDS, MLS_BODIES, ROOM_EPOCHS, SEALED_BODIES, SEALED_READERS, SWEPT, Swept, WELCOMES,
    WRAPS, channel, message,
};
use crate::{
    AccountNumber, Block, ChannelRow, Group, Kind, Leaf, MlsRow, Op, Principal, SealedRow, WrapRow,
    dm_peers, rules,
};

type Offered = Vec<(Vec<u8>, Option<Vec<u8>>)>;

const ONE_TIME: u8 = 0;
const LAST_RESORT: u8 = 1;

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

fn acts_as(ctx: &QueryCtx, signer: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Account(signer.to_vec());
    match ctx.query::<role::Query, role::Reply>(&identity, &asked) {
        Ok(role::Reply::Account(account)) => Ok(account),
        Ok(other) => Err(unexpected_reply(&identity, "Account", &other)),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(None),
        Err(fault) => Err(fault),
    }
}

fn person(ctx: &QueryCtx, account: AccountNumber) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Profile(account);
    let kind = match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Profile(profile) => profile.map(|profile| profile.kind),
        other => return Err(unexpected_reply(&identity, "Profile", &other)),
    };
    match kind {
        Some(Kind::User) => Ok(()),
        _ => Err(unauthorized(format!(
            "account {account} is no person: a conversation with an agent or a program runs on the network and is never sealed"
        ))),
    }
}

fn entry(ctx: &QueryCtx, device: &[u8]) -> Result<Option<(AccountNumber, [u8; 32])>, Error> {
    let registry = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = ::identity::Query::Device {
        key: device.to_vec(),
    };
    let record = match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Device(record) => record,
        other => return Err(unexpected_reply(&registry, "Device", &other)),
    };
    let Some(record) = record else {
        return Ok(None);
    };
    let a_persons_device = matches!(record.kind, ::identity::DeviceKind::Person);
    if !a_persons_device || acts_as(ctx, device)? != Some(record.account) {
        return Ok(None);
    }
    let program = &ctx.env().program;
    let chat_entry = record
        .entries
        .iter()
        .find(|entry| &entry.program == program);
    Ok(chat_entry.map(|entry| (record.account, entry.mls_signature_key)))
}

fn devices_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
    let registry = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = ::identity::Query::Devices {
        account,
        page: store::PageRequest::every(),
    };
    match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Devices(page) => {
            Ok(page.items.into_iter().map(|record| record.key).collect())
        }
        other => Err(unexpected_reply(&registry, "Devices", &other)),
    }
}

fn removals(
    ctx: &QueryCtx,
    after: u64,
    limit: u32,
) -> Result<(Vec<::identity::Removed>, u64), Error> {
    let registry = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = ::identity::Query::Removals { after, limit };
    match ctx.query::<::identity::Query, ::identity::Reply>(&registry, &asked)? {
        ::identity::Reply::Removals { removed, head } => Ok((removed, head)),
        other => Err(unexpected_reply(&registry, "Removals", &other)),
    }
}

pub(crate) fn swept_to(ctx: &QueryCtx) -> Result<(u64, u64), Error> {
    let swept = SWEPT.get(ctx)?.map_or(0, |swept| swept.seq);
    let (_, head) = removals(ctx, swept, 1)?;
    Ok((swept, head))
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

fn group_of(ctx: &QueryCtx, channel_id: &str) -> Result<Group, Error> {
    GROUPS.get(ctx, &channel_id.to_owned())?.ok_or_else(|| {
        wrong_state(format!(
            "{channel_id} has no MLS group yet: a reader's device starts it with SealGroup"
        ))
    })
}

fn mark_behind(ctx: &ExecCtx, channel_id: &str) -> Result<(), Error> {
    let id = channel_id.to_owned();
    let Some(mut group) = GROUPS.get(ctx, &id)? else {
        return Ok(());
    };
    if !group.behind {
        group.behind = true;
        GROUPS.put(ctx, &id, &group);
    }
    Ok(())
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
    let id = channel_id.to_owned();
    if let Some(mut group) = GROUPS.get(ctx, &id)? {
        group.seated.push(account);
        group.behind = true;
        GROUPS.put(ctx, &id, &group);
    }
    Ok(())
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
    let Some(mut group) = GROUPS.get(ctx, &room.id)? else {
        return Ok(());
    };
    group.seated.retain(|seated| seated != account);
    let holds_a_leaf = group.leaves.iter().flatten().any(|leaf| leaf.account == *account);
    if holds_a_leaf {
        group.behind = true;
    }
    GROUPS.put(ctx, &room.id, &group);
    Ok(())
}

fn checked_key_package(
    bytes: &[u8],
    identity: &[u8],
    mls_signature_key: &[u8; 32],
) -> Result<(), Error> {
    let read = mls_check::key_package(bytes)
        .map_err(|refused| invalid(format!("a KeyPackage does not read: {refused}")))?;
    if read.cipher_suite != mls_check::X25519_SUITE {
        return Err(invalid(format!(
            "a KeyPackage is of cipher suite {}, not {}",
            read.cipher_suite,
            mls_check::X25519_SUITE
        )));
    }
    let signs_with_the_entry = read.leaf.signature_key == mls_signature_key.as_slice();
    if !signs_with_the_entry {
        return Err(invalid(
            "a KeyPackage's leaf signature key is not this device's chat MLS key in identity",
        ));
    }
    let names_the_account = read.leaf.identity == identity;
    if !names_the_account {
        return Err(invalid(
            "a KeyPackage's basic credential is not this network and account (chat::credential)",
        ));
    }
    Ok(())
}

pub(crate) fn publish_key_packages(
    ctx: &ExecCtx,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
) -> Result<(), Error> {
    let device = ctx.env().signer()?;
    let account = ctx.sender_account()?;
    let Some((holder, mls_signature_key)) = entry(ctx, &device)? else {
        return Err(unauthorized(
            "this frame's key has no live chat entry on a person's device in identity: publish one with identity's PublishDeviceEntry first",
        ));
    };
    if holder != account {
        return Err(unauthorized("this frame's key is another account's device"));
    }
    person(ctx, account)?;
    let identity = crate::credential(&ctx.env().chain_id, account);
    for bytes in key_packages.iter().chain(last_resort.iter()) {
        checked_key_package(bytes, &identity, &mls_signature_key)?;
    }
    if last_resort.is_some() {
        let held = DEVICE_KEY_PACKAGES.prefix_of(&(device.clone(), mls_signature_key, LAST_RESORT));
        for (_, _, _, hash) in DEVICE_KEY_PACKAGES.scan(ctx, held)? {
            KEY_PACKAGES.remove(ctx, &hash);
            DEVICE_KEY_PACKAGES.remove(ctx, &(device.clone(), mls_signature_key, LAST_RESORT, hash));
        }
    }
    let rows = key_packages
        .into_iter()
        .map(|bytes| (bytes, ONE_TIME))
        .chain(last_resort.map(|bytes| (bytes, LAST_RESORT)));
    for (bytes, kind) in rows {
        let hash: [u8; 32] = Sha256::digest(&bytes).into();
        let row = KeyPackageRow {
            device: device.clone(),
            bytes,
            last_resort: kind == LAST_RESORT,
        };
        KEY_PACKAGES.put(ctx, &hash, &row);
        DEVICE_KEY_PACKAGES.insert(ctx, &(device.clone(), mls_signature_key, kind, hash));
    }
    Ok(())
}

pub(crate) fn seal_group(ctx: &ExecCtx, sender: &Principal, channel_id: &str) -> Result<(), Error> {
    let room = channel(ctx, channel_id)?;
    rules::writable(ctx, &room, sender)?;
    if GROUPS.has(ctx, &room.id) {
        return Err(wrong_state(format!("{} is sealed already", room.id)));
    }
    let accounts = people(ctx, &room)?;
    let device = ctx.env().signer()?;
    let sealer = ctx.sender_account()?;
    let Some((holder, mls_signature_key)) = entry(ctx, &device)? else {
        return Err(wrong_state(
            "this frame's key has no live chat entry in identity: seal from a device, which becomes the group's first leaf",
        ));
    };
    let sealer_reads = holder == sealer && accounts.contains(&sealer);
    if !sealer_reads {
        return Err(unauthorized(format!(
            "account {sealer} does not read {}",
            room.id
        )));
    }
    let seated: Vec<AccountNumber> = accounts
        .iter()
        .copied()
        .filter(|account| *account != sealer)
        .collect();
    let group = Group {
        group_id: crate::group_id(&ctx.env().chain_id, &room.id),
        epoch: 0,
        leaves: vec![Some(Leaf {
            device: device.clone(),
            account: sealer,
            mls_signature_key,
            added: 0,
            rejoining: false,
        })],
        behind: !seated.is_empty(),
        seated,
    };
    GROUPS.put(ctx, &room.id, &group);
    DEVICE_ROOMS.insert(ctx, &(device, room.id.clone()));
    if dm_peers(&room.id).is_none() {
        for account in accounts {
            SEALED_READERS.insert(ctx, &(account, room.id.clone()));
        }
    }
    crate::live::refresh(ctx, &room.id)
}

fn take_key_package(
    ctx: &ExecCtx,
    group: &Group,
    readers: &BTreeSet<AccountNumber>,
    taken: &mut BTreeSet<Vec<u8>>,
    add: &mls_check::Added,
    removes: &[u32],
) -> Result<Leaf, Error> {
    let hash: [u8; 32] = Sha256::digest(&add.key_package_bytes).into();
    let Some(row) = KEY_PACKAGES.get(ctx, &hash)? else {
        return Err(invalid(
            "an add's KeyPackage is none a device published here, or it is used up",
        ));
    };
    let Some((account, mls_signature_key)) = entry(ctx, &row.device)? else {
        return Err(wrong_state(
            "an add's device has no live chat entry in identity",
        ));
    };
    let under_the_current_key = add.key_package.leaf.signature_key == mls_signature_key.as_slice();
    if !under_the_current_key {
        return Err(wrong_state(
            "an add's KeyPackage is signed under a chat MLS key its device has replaced",
        ));
    }
    if !readers.contains(&account) {
        return Err(unauthorized(format!(
            "account {account} does not read this room"
        )));
    }
    let staying = |index: usize| !removes.iter().any(|removed| *removed as usize == index);
    let a_leaf_already = (group.leaves.iter().enumerate()).any(|(index, leaf)| {
        leaf.as_ref().is_some_and(|leaf| leaf.device == row.device) && staying(index)
    });
    let added_twice = !taken.insert(row.device.clone());
    let held = a_leaf_already || added_twice;
    if held {
        return Err(invalid(format!(
            "device {} is added twice",
            abi::hex(&row.device)
        )));
    }
    if row.last_resort {
        let one_time = DEVICE_KEY_PACKAGES
            .prefix_of(&(row.device.clone(), mls_signature_key, ONE_TIME))
            .limit(1);
        let one_time_left = !DEVICE_KEY_PACKAGES.scan(ctx, one_time)?.is_empty();
        if one_time_left {
            return Err(invalid(
                "an add takes a device's last-resort KeyPackage while it has one-time ones left",
            ));
        }
    } else {
        KEY_PACKAGES.remove(ctx, &hash);
        DEVICE_KEY_PACKAGES.remove(ctx, &(row.device.clone(), mls_signature_key, ONE_TIME, hash));
    }
    Ok(Leaf {
        device: row.device,
        account,
        mls_signature_key,
        added: group.epoch,
        rejoining: false,
    })
}

fn has_key_packages(ctx: &QueryCtx, device: &[u8], key: &[u8; 32]) -> Result<bool, Error> {
    let any = DEVICE_KEY_PACKAGES.prefix_of(&(device.to_vec(), *key)).limit(1);
    Ok(!DEVICE_KEY_PACKAGES.scan(ctx, any)?.is_empty())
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
    let mut group = group_of(ctx, &room.id)?;
    let read = mls_check::commit(&bytes)
        .map_err(|refused| invalid(format!("the commit does not read: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the commit is for another group than {}'s",
            room.id
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{} is at epoch {}, not {}: commit on the current epoch",
            room.id, group.epoch, read.epoch
        )));
    }
    let device = ctx.env().signer()?;
    let committer = group
        .leaves
        .get(read.committer as usize)
        .cloned()
        .flatten()
        .ok_or_else(|| invalid(format!("leaf {} holds no member", read.committer)))?;
    if committer.device != device {
        return Err(unauthorized(format!(
            "leaf {} is another device's: a commit is framed by its committer's key",
            read.committer
        )));
    }
    let Some((_, mls_signature_key)) = entry(ctx, &device)? else {
        return Err(unauthorized(
            "this frame's key has no live chat entry in identity",
        ));
    };
    let committer_key = match &read.path_leaf {
        Some(leaf) => leaf.signature_key.clone(),
        None => committer.mls_signature_key.to_vec(),
    };
    if committer_key != mls_signature_key.as_slice() {
        return Err(invalid(
            "the committer's leaf signature key is not its device's chat MLS key in identity: commit with a path under the current key",
        ));
    }
    if !read.adds.is_empty() && welcome.is_none() {
        return Err(invalid(
            "a commit that adds carries the welcome its new members join by",
        ));
    }
    let readers = reader_accounts(ctx, &room)?;
    let mut taken = BTreeSet::new();
    let mut added = Vec::new();
    for add in &read.adds {
        added.push(take_key_package(
            ctx,
            &group,
            &readers,
            &mut taken,
            add,
            &read.removes,
        )?);
    }
    let removed: Vec<Vec<u8>> = read
        .removes
        .iter()
        .filter_map(|leaf| group.leaves.get(*leaf as usize).cloned().flatten())
        .map(|leaf| leaf.device)
        .collect();
    mls_check::place(&mut group.leaves, &read.removes, added)
        .map_err(|refused| invalid(format!("the commit's leaves do not place: {refused}")))?;
    if let Some(Some(leaf)) = group.leaves.get_mut(read.committer as usize) {
        leaf.mls_signature_key = mls_signature_key;
    }
    for (index, leaf) in group.leaves.iter().enumerate() {
        let Some(leaf) = leaf else {
            continue;
        };
        let live = entry(ctx, &leaf.device)? == Some((leaf.account, leaf.mls_signature_key));
        let stays = live && readers.contains(&leaf.account) && !leaf.rejoining;
        if !stays {
            return Err(wrong_state(format!(
                "leaf {index} (device {}) is no reader's live device, or asked to rejoin: remove it in this commit",
                abi::hex(&leaf.device)
            )));
        }
    }
    for account in &group.seated {
        for held in devices_of(ctx, *account)? {
            let joinable = match entry(ctx, &held)? {
                Some((_, key)) => has_key_packages(ctx, &held, &key)?,
                None => false,
            };
            let left_out = joinable && !taken.contains(&held);
            if left_out {
                return Err(wrong_state(format!(
                    "account {account} was seated since the last commit: add its device {}",
                    abi::hex(&held)
                )));
            }
        }
    }
    COMMITS.put(ctx, &(room.id.clone(), group.epoch), &bytes);
    if let Some(welcome) = welcome {
        WELCOMES.put(ctx, &(room.id.clone(), group.epoch), &welcome);
    }
    for device in removed {
        DEVICE_ROOMS.remove(ctx, &(device, room.id.clone()));
    }
    for device in taken {
        DEVICE_ROOMS.insert(ctx, &(device, room.id.clone()));
    }
    group.epoch += 1;
    group.behind = false;
    group.seated.clear();
    GROUPS.put(ctx, &room.id, &group);
    Ok(())
}

pub(crate) fn sweep(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let mut swept = SWEPT.get(ctx)?.unwrap_or(Swept {
        seq: 0,
        after_room: None,
    });
    let (removed, head) = removals(ctx, swept.seq, limit)?;
    let program = ctx.env().program.clone();
    let page = u64::from(limit.max(1));
    for gone in removed {
        let concerns_chat = gone.program.as_ref().is_none_or(|named| *named == program);
        if concerns_chat {
            let mut rooms = DEVICE_ROOMS.prefix_of(&gone.key);
            if let Some(after) = &swept.after_room {
                rooms = rooms.after(DEVICE_ROOMS.key(&(gone.key.clone(), after.clone())));
            }
            let held = DEVICE_ROOMS.scan(ctx, rooms.limit(page + 1))?;
            let more = held.len() as u64 > page;
            for (_, room) in held.iter().take(page as usize) {
                mark_behind(ctx, room)?;
            }
            if more {
                swept.after_room = held.get(page as usize - 1).map(|(_, room)| room.clone());
                SWEPT.put(ctx, &swept);
                ctx.set_return_data(abi::encode(&true));
                return Ok(());
            }
        }
        swept = Swept {
            seq: gone.seq,
            after_room: None,
        };
    }
    SWEPT.put(ctx, &swept);
    ctx.set_return_data(abi::encode(&(swept.seq < head)));
    Ok(())
}

pub(crate) fn rejoin(ctx: &ExecCtx, channel_id: &str) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    let device = ctx.env().signer()?;
    let mut group = group_of(ctx, channel_id)?;
    let held = (group.leaves.iter_mut().flatten())
        .find(|leaf| leaf.device == device && leaf.account == account);
    let Some(leaf) = held else {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {channel_id}'s group"
        )));
    };
    leaf.rejoining = true;
    group.behind = true;
    GROUPS.put(ctx, &channel_id.to_owned(), &group);
    Ok(())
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
    if !DEVICE_ROOMS.has(ctx, &(device, channel_id.clone())) {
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
    let read = mls_check::application(&mls_message).map_err(|refused| {
        invalid(format!(
            "the post is no MLS application message: {refused}"
        ))
    })?;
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

pub(crate) fn group(ctx: &QueryCtx, channel_id: &str) -> Result<Option<Group>, Error> {
    GROUPS.get(ctx, &channel_id.to_owned())
}

pub(crate) fn commits(
    ctx: &QueryCtx,
    channel_id: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let id = channel_id.to_owned();
    let mut range = COMMITS.prefix_of(&id);
    range.start = COMMITS.key(&(id, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(COMMITS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), bytes)| (epoch, bytes))
        .collect())
}

pub(crate) fn welcome(
    ctx: &QueryCtx,
    channel_id: &str,
    epoch: u64,
) -> Result<Option<Vec<u8>>, Error> {
    WELCOMES.get(ctx, &(channel_id.to_owned(), epoch))
}

pub(crate) fn key_packages(
    ctx: &QueryCtx,
    devices: &[Vec<u8>],
) -> Result<Offered, Error> {
    let mut answered = Vec::new();
    for device in devices {
        let usable = match entry(ctx, device)? {
            Some((_, key)) => {
                let first = DEVICE_KEY_PACKAGES.prefix_of(&(device.clone(), key)).limit(1);
                match DEVICE_KEY_PACKAGES.scan(ctx, first)?.first() {
                    Some((_, _, _, hash)) => KEY_PACKAGES.get(ctx, hash)?.map(|row| row.bytes),
                    None => None,
                }
            }
            None => None,
        };
        answered.push((device.clone(), usable));
    }
    Ok(answered)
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
