//! Sealed conversations: a peers-only one, or one its program keeps to the members it follows, whose
//! posts are MLS (RFC 9420) application messages to its group, one leaf per reader's device; this
//! checks the framing and the leaf table (mls-check), each device does the crypto.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use mls_groups::{Admits, GROUPS, group_of, member, person};

use crate::state::{
    ARCHIVE, ARCHIVE_CHAINS, DEVICE_GENERATIONS, FOLLOWING, MESSAGE_IDS, MLS_BODIES, ROOM_EPOCHS,
    SEALED_BODIES, SEALED_READERS, WRAPS, message,
};
use crate::{
    AccountNumber, ArchiveRow, Block, MlsRow, Op, Posting, Principal, Resource, SealedRow, WrapRow,
    rules,
};

pub(crate) use mls_groups::{
    commits, group, key_packages, publish_key_packages, rejoin, sweep, swept_to, welcome,
};

pub(crate) const PEOPLE: Admits = Admits::People;

enum Takes<'a> {
    Any,
    Emoji(&'a str),
    Never,
}

fn in_conversation(op: &Op) -> Option<(&Resource, Takes<'_>)> {
    let (resource, takes) = match op {
        Op::SealGroup { resource }
        | Op::Rejoin { resource }
        | Op::Archive { resource, .. }
        | Op::Commit { resource, .. }
        | Op::Delete { resource, .. }
        | Op::Take { resource, .. }
        | Op::Release { resource, .. }
        | Op::Answer { resource, .. }
        | Op::AnswerFor { resource, .. }
        | Op::Break { resource, .. }
        | Op::PrepareLive { resource }
        | Op::Listen { resource, .. }
        | Op::SetNotices { resource, .. }
        | Op::Watch { resource, .. }
        | Op::ChooseForMany { resource, .. }
        | Op::Follow { resource, .. }
        | Op::Save { resource, .. }
        | Op::React {
            resource,
            on: false,
            ..
        } => (resource, Takes::Any),
        Op::PostMls { at, .. } | Op::PostAccountMls { at, .. } => (&at.resource, Takes::Any),
        Op::React {
            resource, emoji, ..
        } => (resource, Takes::Emoji(emoji)),
        Op::Post { at, .. } | Op::PostText { at, .. } | Op::Notify { at, .. } => {
            (&at.resource, Takes::Never)
        }
        Op::Relay { resource, .. } => (resource, Takes::Never),
        Op::Edit { resource, .. } => (resource, Takes::Never),
        Op::WatchPlaces { .. }
        | Op::WatchPosts { .. }
        | Op::PublishKeyPackages { .. }
        | Op::AccountKey { .. }
        | Op::PublishAccountKeyPackages { .. }
        | Op::Sweep { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Register { .. }
        | Op::RegisterHearing { .. }
        | Op::RegisterPartLabel { .. }
        | Op::RegisterPlaceOf { .. }
        | Op::Switch { .. }
        | Op::Retell { .. }
        | Op::Migrate { .. }
        | Op::FillDiscussions { .. }
        | Op::Move { .. }
        | Op::SealDevices { .. }
        | Op::CommitDevices { .. }
        | Op::Responded { .. }
        | Op::EndedUnanswered { .. } => return None,
    };
    Some((resource, takes))
}

pub(crate) fn admitted(ctx: &QueryCtx, op: &Op) -> Result<(), Error> {
    let Some((resource, takes)) = in_conversation(op) else {
        return Ok(());
    };
    let root_key = resource.key();
    if !is_sealed(ctx, &root_key) {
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
        Takes::Never => Err(wrong_state(format!(
            "{root_key} is sealed: it takes sealed posts and ops that carry no text"
        ))),
    }
}

pub(crate) fn is_sealed(ctx: &QueryCtx, root_key: &str) -> bool {
    let id = root_key.to_owned();
    GROUPS.has(ctx, &id) || ROOM_EPOCHS.has(ctx, &id)
}

fn readers(ctx: &QueryCtx, root_key: &str) -> Result<Vec<AccountNumber>, Error> {
    if let Some(peers) = crate::opened::peers(ctx, root_key)? {
        return Ok(peers);
    }
    let kept_to_members =
        crate::opened::told(ctx, root_key)?.is_some_and(|access| access.posting == Posting::Asked);
    if !kept_to_members {
        return Err(invalid(format!(
            "{root_key} is open to every poster, so its readers are anyone: only a peers-only conversation or one its program keeps to members is sealed"
        )));
    }
    let resource_key = crate::address::resource_key(root_key).to_owned();
    let followers = FOLLOWING.scan(ctx, FOLLOWING.prefix_of(&resource_key))?;
    Ok(followers.into_iter().map(|(_, account)| account).collect())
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

fn people(ctx: &QueryCtx, root_key: &str) -> Result<Vec<AccountNumber>, Error> {
    let accounts = readers(ctx, root_key)?;
    for account in &accounts {
        reader_account(ctx, &Principal::Account(*account))?;
        person(ctx, *account)?;
    }
    Ok(accounts)
}

fn reader_accounts(ctx: &QueryCtx, root_key: &str) -> Result<BTreeSet<AccountNumber>, Error> {
    Ok(readers(ctx, root_key)?.into_iter().collect())
}

pub(crate) fn seated(ctx: &ExecCtx, root_key: &str, principal: &Principal) -> Result<(), Error> {
    let is_sealed_group =
        is_sealed(ctx, root_key) && crate::opened::peers(ctx, root_key)?.is_none();
    if !is_sealed_group {
        return Ok(());
    }
    let account = reader_account(ctx, principal)?;
    person(ctx, account)?;
    let key = (account, root_key.to_owned());
    if SEALED_READERS.has(ctx, &key) {
        return Ok(());
    }
    SEALED_READERS.insert(ctx, &key);
    mls_groups::seat(ctx, root_key, account)
}

pub(crate) fn unseated(ctx: &ExecCtx, root_key: &str, account: AccountNumber) -> Result<(), Error> {
    let key = (account, root_key.to_owned());
    if !SEALED_READERS.has(ctx, &key) {
        return Ok(());
    }
    SEALED_READERS.remove(ctx, &key);
    mls_groups::unseat(ctx, root_key, account)
}

pub(crate) fn seal_group(ctx: &ExecCtx, sender: &Principal, root_key: &str) -> Result<(), Error> {
    let access = crate::opened::opened(ctx, root_key)?;
    crate::opened::may_post(ctx, root_key, sender)?;
    let group_id = access
        .group
        .unwrap_or_else(|| crate::group_id(&ctx.env().chain_id, root_key));
    let program = owner(root_key)?;
    let accounts = mls_groups::found(ctx, root_key, &program, group_id, || people(ctx, root_key))?;
    let sealer = ctx.sender_account()?;
    for account in accounts.iter().filter(|account| **account != sealer) {
        mls_groups::seat(ctx, root_key, *account)?;
    }
    if crate::opened::peers(ctx, root_key)?.is_none() {
        for account in accounts {
            SEALED_READERS.insert(ctx, &(account, root_key.to_owned()));
        }
    }
    crate::live::refresh(ctx, root_key)
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    bytes: Vec<u8>,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let readers = || reader_accounts(ctx, root_key);
    mls_groups::commit(
        ctx,
        root_key,
        &owner(root_key)?,
        readers,
        PEOPLE,
        bytes,
        welcome,
    )
}

pub(crate) fn program_of(root_key: &str) -> Option<String> {
    Resource::of_key(root_key).map(|resource| resource.program)
}

pub(crate) fn swept_program(key: &str) -> Option<String> {
    program_of(key).or_else(|| devices_program(key))
}

fn devices_program(key: &str) -> Option<String> {
    let (rest, generation) = key.strip_prefix("devices/")?.rsplit_once('/')?;
    let (program, account) = rest.rsplit_once('/')?;
    let (account, generation) = (account.parse().ok()?, generation.parse().ok()?);
    (devices_key(program, account, generation) == key).then(|| program.to_owned())
}

fn owner(root_key: &str) -> Result<String, Error> {
    program_of(root_key).ok_or_else(|| invalid(format!("{root_key} names no resource")))
}

pub(crate) fn post_mls(
    ctx: &ExecCtx,
    sender: &Principal,
    (root_key, thread): (String, Option<u64>),
    message_id: String,
    mls_message: Vec<u8>,
    in_channel: bool,
    generation_id: Option<Vec<u8>>,
) -> Result<(), Error> {
    ctx.sender_account()?;
    let group = group_of(ctx, &root_key)?;
    if group.behind {
        return Err(wrong_state(format!(
            "commit first: {root_key}'s readers or a device of its group moved since its last commit"
        )));
    }
    if let Some(account) = mls_groups::stale_account(ctx, &group)? {
        return Err(wrong_state(format!(
            "commit first: account {account}'s leaf in {root_key} is under an account key its device group retired or replaced"
        )));
    }
    let device = ctx.env().signer()?;
    let acts = match &generation_id {
        None => mls_groups::holds_leaf(ctx, &device, &root_key),
        Some(_) => mls_groups::acts_for_account(ctx, &device, &group)?,
    };
    if !acts {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {root_key}'s group it posts as: post from a device a commit added, or as an account leaf from a device of its device group"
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
            "the post is for another group than {root_key}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{root_key} is at epoch {}, not {}: encrypt at the current epoch",
            group.epoch, read.epoch
        )));
    }
    if let Some(generation_id) = generation_id {
        if generation_id.is_empty() {
            return Err(invalid("an account leaf's post carries its generation id"));
        }
        let at = (root_key.clone(), group.epoch, generation_id);
        if crate::state::ACCOUNT_GENERATIONS.has(ctx, &at) {
            return Err(wrong_state(crate::GENERATION_TAKEN));
        }
        crate::state::ACCOUNT_GENERATIONS.insert(ctx, &at);
    }
    let blocks = vec![Block::paragraph(crate::SEALED)];
    crate::ops::write_placed(
        ctx,
        sender,
        root_key.clone(),
        message_id.clone(),
        blocks,
        thread,
        in_channel,
    )?;
    let Some((_, seq)) = MESSAGE_IDS.get(ctx, &message_id)? else {
        return Err(wrong_state(format!("{message_id} was not written")));
    };
    MLS_BODIES.put(ctx, &(root_key, seq), &mls_message);
    Ok(())
}

pub(crate) fn mls_sealed(
    ctx: &QueryCtx,
    root_key: &str,
    after: u64,
    limit: u32,
) -> Result<Vec<MlsRow>, Error> {
    let id = root_key.to_owned();
    let mut range = MLS_BODIES.prefix_of(&id);
    range.start = MLS_BODIES.key(&(id, after.saturating_add(1)));
    let range = range.limit(u64::from(limit.max(1)));
    let mut rows = Vec::new();
    for ((_, seq), mls_message) in MLS_BODIES.scan(ctx, range)? {
        let row = message(ctx, root_key, seq)?;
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

pub(crate) fn sealing(ctx: &QueryCtx, root_keys: &[String]) -> Result<Vec<(Resource, u64)>, Error> {
    let mut sealed = Vec::new();
    for id in root_keys {
        let Some(resource) = Resource::of_key(id) else {
            continue;
        };
        if let Some(epoch) = ROOM_EPOCHS.get(ctx, id)? {
            sealed.push((resource, epoch));
        }
    }
    Ok(sealed)
}

pub(crate) fn wraps(
    ctx: &QueryCtx,
    root_key: &str,
    devices: &[[u8; 32]],
) -> Result<Vec<WrapRow>, Error> {
    let mut rows = Vec::new();
    for device in devices {
        let at = WRAPS.prefix_of(&(root_key.to_owned(), *device));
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
    root_key: &str,
    seqs: &[u64],
) -> Result<Vec<SealedRow>, Error> {
    let mut rows = Vec::new();
    for &seq in seqs {
        let Some(body) = SEALED_BODIES.get(ctx, &(root_key.to_owned(), seq))? else {
            continue;
        };
        let row = message(ctx, root_key, seq)?;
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

fn devices_base(program: &str, account: AccountNumber) -> String {
    format!("devices/{program}/{account}")
}

pub(crate) fn devices_key(program: &str, account: AccountNumber, generation: u64) -> String {
    format!("devices/{program}/{account}/{generation}")
}

fn device_program(program: &str) -> Result<String, Error> {
    match ::program::is_id(program) {
        true => Ok(program.to_owned()),
        false => Err(invalid(format!("{program} is not a program id"))),
    }
}

fn live_leaf(ctx: &QueryCtx, program: &String, group: &mls_groups::Group) -> Result<bool, Error> {
    for leaf in group.leaves.iter().flatten() {
        let entry = mls_groups::entry(ctx, &leaf.device, program, PEOPLE)?;
        let live = entry
            .is_some_and(|(account, key)| account == leaf.account && key == leaf.mls_signature_key);
        if live {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn seal_devices(ctx: &ExecCtx, program: &str, generation: u64) -> Result<(), Error> {
    let program = device_program(program)?;
    let account = ctx.sender_account()?;
    person(ctx, account)?;
    let base = devices_base(&program, account);
    let next = match DEVICE_GENERATIONS.get(ctx, &base)? {
        None => 0,
        Some(current) => {
            let group = group_of(ctx, &devices_key(&program, account, current))?;
            if live_leaf(ctx, &program, &group)? {
                return Err(wrong_state(format!(
                    "{base}/{current} holds a live device of yours: that device adds this one"
                )));
            }
            current + 1
        }
    };
    if generation != next {
        return Err(wrong_state(format!(
            "{base}'s next generation is {next}, not {generation}"
        )));
    }
    let key = devices_key(&program, account, generation);
    let group_id = crate::group_id(&ctx.env().chain_id, &key);
    mls_groups::found(ctx, &key, &program, group_id, || {
        Ok::<_, Error>(vec![account])
    })?;
    DEVICE_GENERATIONS.put(ctx, &base, &generation);
    Ok(())
}

fn current_devices(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<(u64, String), Error> {
    let base = devices_base(program, account);
    let generation = DEVICE_GENERATIONS.get(ctx, &base)?.ok_or_else(|| {
        wrong_state(format!(
            "{base} has no device group yet: SealDevices starts it"
        ))
    })?;
    Ok((generation, devices_key(program, account, generation)))
}

pub(crate) fn account_key(
    ctx: &ExecCtx,
    program: &str,
    generation: u64,
    epoch: u64,
    mls_signature_key: [u8; 32],
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let program = device_program(program)?;
    let account = ctx.sender_account()?;
    let (current, key) = current_devices(ctx, &program, account)?;
    if generation != current {
        return Err(wrong_state(format!(
            "your device group for {program} is at generation {current}, not {generation}"
        )));
    }
    mls_groups::set_account_key(ctx, &program, &key, epoch, mls_signature_key, sealed)
}

pub(crate) fn publish_account_key_packages(
    ctx: &ExecCtx,
    program: &str,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
    upload: Vec<u8>,
) -> Result<(), Error> {
    let program = device_program(program)?;
    mls_groups::publish_account_key_packages(ctx, &program, key_packages, last_resort, upload)
}

pub(crate) fn account_uploads(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, u64, Vec<u8>)>, Error> {
    mls_groups::account_uploads(ctx, &program.to_owned(), account, from, limit)
}

pub(crate) fn account_key_of(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<Option<crate::AccountKey>, Error> {
    mls_groups::account_key(ctx, &program.to_owned(), account)
}

pub(crate) fn commit_devices(
    ctx: &ExecCtx,
    program: &str,
    commit: Vec<u8>,
    welcome: Option<Vec<u8>>,
    chain: Vec<u8>,
) -> Result<(), Error> {
    if chain.is_empty() {
        return Err(invalid(
            "a device group's commit carries the archive key of the epoch it leaves, sealed under the one it makes",
        ));
    }
    let program = device_program(program)?;
    let account = ctx.sender_account()?;
    let (_, key) = current_devices(ctx, &program, account)?;
    let readers = || Ok::<_, Error>(BTreeSet::from([account]));
    mls_groups::commit(ctx, &key, &program, readers, PEOPLE, commit, welcome)?;
    let epoch = group_of(ctx, &key)?.epoch;
    ARCHIVE_CHAINS.put(ctx, &(key, epoch), &chain);
    Ok(())
}

pub(crate) fn archive(
    ctx: &ExecCtx,
    root_key: &str,
    epoch: u64,
    generation: u64,
    devices_epoch: u64,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid("an archive row carries the sealed group state"));
    }
    let room = group_of(ctx, root_key)?;
    let leaf = member(ctx, root_key, &room)?;
    if epoch > room.epoch {
        return Err(invalid(format!(
            "{root_key} is at epoch {}: archive an epoch it has reached",
            room.epoch
        )));
    }
    let (current, mine) = current_devices(ctx, &owner(root_key)?, leaf.account)?;
    if generation != current {
        return Err(wrong_state(format!(
            "{mine} is the current device group: archive under it"
        )));
    }
    let devices = group_of(ctx, &mine)?;
    member(ctx, &mine, &devices)?;
    if devices_epoch > devices.epoch {
        return Err(invalid(format!(
            "{mine} is at epoch {}: seal under an archive key it has reached",
            devices.epoch
        )));
    }
    let row = (root_key.to_owned(), leaf.account, epoch);
    if !ARCHIVE.has(ctx, &row) {
        ARCHIVE.put(ctx, &row, &(generation, devices_epoch, sealed));
    }
    Ok(())
}

pub(crate) fn device_group(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<Option<(u64, mls_groups::Group)>, Error> {
    let Some(generation) = DEVICE_GENERATIONS.get(ctx, &devices_base(program, account))? else {
        return Ok(None);
    };
    let key = devices_key(program, account, generation);
    Ok(group(ctx, &key)?.map(|group| (generation, group)))
}

pub(crate) fn archive_chain(
    ctx: &QueryCtx,
    key: String,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, Vec<u8>)>, Error> {
    let mut range = ARCHIVE_CHAINS.prefix_of(&key);
    range.start = ARCHIVE_CHAINS.key(&(key, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(ARCHIVE_CHAINS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, epoch), sealed)| (epoch, sealed))
        .collect())
}

pub(crate) fn archived(
    ctx: &QueryCtx,
    root_key: &str,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<ArchiveRow>, Error> {
    let mut range = ARCHIVE.prefix_of(&(root_key.to_owned(), account));
    range.start = ARCHIVE.key(&(root_key.to_owned(), account, from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(ARCHIVE
        .scan(ctx, range)?
        .into_iter()
        .map(
            |((_, _, epoch), (generation, devices_epoch, sealed))| ArchiveRow {
                epoch,
                generation,
                devices_epoch,
                sealed,
            },
        )
        .collect())
}
