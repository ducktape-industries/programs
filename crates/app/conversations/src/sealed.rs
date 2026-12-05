//! Sealed conversations: a peers-only one, or one its program keeps to the members it follows, whose
//! posts are MLS (RFC 9420) application messages to its group, one leaf per reader's device; this
//! checks the framing and the leaf table (mls-check), each device does the crypto.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};
use mls_groups::{Admits, GROUPS, group_of, person};

use crate::state::{
    FOLLOWING, MESSAGE_IDS, MLS_BODIES, ROOM_EPOCHS, SEALED_BODIES, SEALED_READERS, WRAPS, message,
};
use crate::{
    AccountNumber, Block, MlsRow, Op, Posting, Principal, Resource, SealedRow, WrapRow, rules,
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
        | Op::Commit { resource, .. }
        | Op::Delete { resource, .. }
        | Op::Take { resource, .. }
        | Op::Release { resource, .. }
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
        Op::PostMls { at, .. } => (&at.resource, Takes::Any),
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
        | Op::Sweep { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Register { .. }
        | Op::RegisterHearing { .. }
        | Op::RegisterPartLabel { .. }
        | Op::Switch { .. }
        | Op::Retell { .. }
        | Op::Migrate { .. }
        | Op::FillResponders { .. }
        | Op::Move { .. } => return None,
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

fn owner(root_key: &str) -> Result<String, Error> {
    program_of(root_key).ok_or_else(|| invalid(format!("{root_key} names no resource")))
}

pub(crate) fn post_mls(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: String,
    message_id: String,
    thread: Option<u64>,
    mls_message: Vec<u8>,
    in_channel: bool,
) -> Result<(), Error> {
    ctx.sender_account()?;
    let group = group_of(ctx, &root_key)?;
    if group.behind {
        return Err(wrong_state(format!(
            "commit first: {root_key}'s readers or a device of its group moved since its last commit"
        )));
    }
    let device = ctx.env().signer()?;
    if !mls_groups::holds_leaf(ctx, &device, &root_key) {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {root_key}'s group: post from a device a commit added"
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
