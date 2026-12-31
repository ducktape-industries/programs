//! Sealed conversations: a peers-only one, or one its program keeps to the members it follows, whose
//! posts are MLS (RFC 9420) application messages to its group, one leaf per reader's device. This
//! checks the framing and the leaf table (mls-check); `across` has another network's group, and
//! `agent_words` what is said to an agent, which holds no leaf.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, unauthorized, wrong_state};
use abi::open::Open;
use mls_groups::{AccountPool, Admits, Asked, GROUPS, PoolUpload, Registry, person};

use crate::legacy::Legacy;
use crate::state::{
    ARCHIVE, FOLLOWING, HEADS, MESSAGE_IDS, MLS_BODIES, RESTARTS, ROOM_EPOCHS, SEALED_BODIES,
    SEALED_READERS, WRAPS, message,
};
use crate::{
    Access, AccountNumber, ArchiveRow, Block, Carried, MlsRow, Op, Posting, Principal, Readers,
    Resource, Restart, SealedRow, WrapRow, rules,
};

pub(crate) use mls_groups::{
    commits, generation, key_packages, publish_key_packages, rejoin, welcome,
};

pub(crate) const PEOPLE: Admits = Admits::People;

enum Takes<'a> {
    Any,
    Emoji(&'a str),
    Words(Clear<'a>),
    Never,
}

/// Words written in the clear, which in an encrypted conversation with an agent it alone writes.
enum Clear<'a> {
    Post(&'a crate::Address),
    Edit(u64),
}

#[allow(deprecated)]
fn in_conversation(op: &Op) -> Option<(&Resource, Takes<'_>)> {
    let (resource, takes) = match op {
        Op::SealGroup { resource }
        | Op::RestartGroup { resource, .. }
        | Op::Rejoin { resource }
        | Op::Archive { resource, .. }
        | Op::ArchiveAt { resource, .. }
        | Op::Commit { resource, .. }
        | Op::Delete { resource, .. }
        | Op::Report { resource, .. }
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
        | Op::WriteDown { resource, .. }
        | Op::AskKeys { resource }
        | Op::TakeNews { resource, .. }
        | Op::NewsRefused { resource, .. }
        | Op::ArchiveThere { resource, .. }
        | Op::React {
            resource,
            on: false,
            ..
        }
        | Op::PostSealed { resource, .. } => (resource, Takes::Any),
        Op::PostMls { at, .. } | Op::PostAccountMls { at, .. } | Op::PostMlsFiles { at, .. } => {
            (&at.resource, Takes::Any)
        }
        Op::React {
            resource, emoji, ..
        } => (resource, Takes::Emoji(emoji)),
        Op::Post { at, .. } | Op::PostText { at, .. } => {
            (&at.resource, Takes::Words(Clear::Post(at)))
        }
        Op::Notify { at, .. } => (&at.resource, Takes::Never),
        Op::Relay {
            resource, write, ..
        } => (resource, carried(write)),
        Op::Edit { resource, seq, .. } | Op::EditOver { resource, seq, .. } => {
            (resource, Takes::Words(Clear::Edit(*seq)))
        }
        Op::ShowWebPage { resource, .. } => (resource, Takes::Never),
        Op::DropWatches
        | Op::PublishKeyPackages { .. }
        | Op::PublishAccountKeyPackages { .. }
        | Op::AddEmoji { .. }
        | Op::RemoveEmoji { .. }
        | Op::Register { .. }
        | Op::RegisterHearing { .. }
        | Op::RegisterMembers { .. }
        | Op::RegisterNaming { .. }
        | Op::RegisterWritten { .. }
        | Op::RegisterPartLabel { .. }
        | Op::RegisterPlaceOf { .. }
        | Op::RegisterLinkPlace { .. }
        | Op::RegisterLinking { .. }
        | Op::RegisterSealing { .. }
        | Op::AnswerAsks { .. }
        | Op::Switch { .. }
        | Op::Retell { .. }
        | Op::Move { .. }
        | Op::SettleReport { .. }
        | Op::KeepDrafts { .. }
        | Op::KeepFile { .. }
        | Op::DropFile { .. }
        | Op::CarryOn
        | Op::Transcribed { .. } => return None,
    };
    Some((resource, takes))
}

fn carried(write: &Carried) -> Takes<'_> {
    match write {
        Carried::Sealed { .. } | Carried::Delete { .. } | Carried::React { on: false, .. } => {
            Takes::Any
        }
        Carried::React { emoji, .. } => Takes::Emoji(emoji),
        Carried::Post { .. } | Carried::Notify { .. } | Carried::Edit { .. } => Takes::Never,
    }
}

fn nothing_in_the_clear(root_key: &str) -> Error {
    wrong_state(format!(
        "{root_key} takes sealed posts and ops that carry no text, so nothing is said there in the clear: its people write from their own apps, and an agent says it in a place that isn't sealed"
    ))
}

fn in_the_clear(
    ctx: &QueryCtx,
    sender: &Principal,
    root_key: &str,
    clear: &Clear<'_>,
) -> Result<(), Error> {
    if !crate::agent_words::is_its_agent(ctx, root_key, sender)? {
        return Err(nothing_in_the_clear(root_key));
    }
    match clear {
        Clear::Post(at) if !at.anchor.is_empty() => Err(wrong_state(format!(
            "{root_key} is encrypted and has no threads: post at its top level, where everyone on the network can read it"
        ))),
        Clear::Edit(seq) if holds(ctx, root_key, *seq) => Err(wrong_state(format!(
            "message {seq} of {root_key} is encrypted, and an edit would put it in the clear: say what is new in your next answer"
        ))),
        Clear::Post(_) | Clear::Edit(_) => Ok(()),
    }
}

pub(crate) fn admitted(ctx: &QueryCtx, sender: &Principal, op: &Op) -> Result<(), Error> {
    let Some((resource, takes)) = in_conversation(op) else {
        return Ok(());
    };
    let carries_words = !matches!(takes, Takes::Any);
    let root_key = resource.key();
    let is_judged = carries_words && takes_sealed_alone(ctx, &root_key)?;
    if !is_judged {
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
        Takes::Words(clear) => in_the_clear(ctx, sender, &root_key, &clear),
        Takes::Never => Err(nothing_in_the_clear(&root_key)),
    }
}

pub(crate) fn holds(ctx: &QueryCtx, root_key: &str, seq: u64) -> bool {
    let at = (root_key.to_owned(), seq);
    let is_an_mls_post = MLS_BODIES.has(ctx, &at) || SEALED_BODIES.has(ctx, &at);
    is_an_mls_post || crate::agent_words::AGENT_WORDS.has(ctx, &at)
}

/// Whether its people say nothing there in the clear any more: to a group of their own devices, or to an
/// agent.
pub(crate) fn keeps_words_sealed(ctx: &QueryCtx, root_key: &str) -> bool {
    is_sealed(ctx, root_key) || crate::agent_words::is_encrypted(ctx, root_key)
}

/// Whether it has a group of its people's devices, whose messages alone say what is said there.
pub(crate) fn is_sealed(ctx: &QueryCtx, root_key: &str) -> bool {
    let id = root_key.to_owned();
    let there = crate::across::there(root_key);
    GROUPS.has(ctx, &id) || ROOM_EPOCHS.has(ctx, &id) || GROUPS.has(ctx, &there)
}

pub(crate) fn takes_sealed_alone(ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
    Ok(keeps_words_sealed(ctx, root_key) || crate::opened::takes_sealed_alone(ctx, root_key)?)
}

pub(crate) fn stays_with_its_readers(
    ctx: &QueryCtx,
    root_key: &str,
    next: &Access,
) -> Result<(), Error> {
    if !keeps_words_sealed(ctx, root_key) {
        return Ok(());
    }
    let named_a_group =
        crate::opened::told(ctx, root_key)?.is_some_and(|access| access.group.is_some());
    let stays = match (&next.readers, &next.posting) {
        (Readers::Peers(_), _) | (Readers::Anyone, Posting::Asked) => true,
        (Readers::Anyone, Posting::Anyone) => false,
        (Readers::Anyone, Posting::Closed) => next.group.is_some() || !named_a_group,
    };
    match stays {
        true => Ok(()),
        false => Err(wrong_state(
            "a sealed conversation stays with its members, so it can't be opened to everyone: keep it to its members, and start a new one for everyone",
        )),
    }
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
    let followers = followers.into_iter().map(|(_, account)| account).collect();
    crate::asked::members(ctx, root_key, followers)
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
    let direct = crate::opened::peers(ctx, root_key)?.is_some();
    let accounts = readers(ctx, root_key)?;
    for account in &accounts {
        reader_account(ctx, &Principal::Account(*account))?;
        match direct {
            true => person::<Legacy>(ctx, *account)?,
            false => person::<Asked>(ctx, *account)?,
        }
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
    person::<Asked>(ctx, account)?;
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
    begin(ctx, sender, root_key, Start::First)
}

enum Start {
    First,
    Again,
}

fn begin(ctx: &ExecCtx, sender: &Principal, root_key: &str, start: Start) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let group_id = crate::opened::group_named(ctx, root_key)?;
    let program = owner(root_key)?;
    let readers = || people(ctx, root_key);
    let accounts = match start {
        Start::First => mls_groups::found::<Legacy>(ctx, root_key, &program, group_id, readers),
        Start::Again => mls_groups::restart::<Legacy>(ctx, root_key, &program, group_id, readers),
    }?;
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

pub(crate) fn restart_group(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    generation: u64,
) -> Result<(), Error> {
    let next = mls_groups::generation(ctx, root_key)? + 1;
    if generation != next {
        return Err(wrong_state(format!(
            "{root_key}'s next group is generation {next}, not {generation}: read its group again"
        )));
    }
    let before = crate::seats::of(ctx, root_key)?;
    begin(ctx, sender, root_key, Start::Again)?;
    let newest = HEADS.get(ctx, &root_key.to_owned())?.unwrap_or(0);
    RESTARTS.put(ctx, &(root_key.to_owned(), generation), &newest);
    crate::seats::committed(ctx, root_key, &before)
}

pub(crate) fn restarts(
    ctx: &QueryCtx,
    root_key: &str,
    from: u64,
    limit: u32,
) -> Result<Vec<Open<Restart>>, Error> {
    let mut range = RESTARTS.prefix_of(&root_key.to_owned());
    range.start = RESTARTS.key(&(root_key.to_owned(), from));
    let range = range.limit(u64::from(limit.max(1)));
    Ok(RESTARTS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, generation), newest)| Restart { generation, newest }.into())
        .collect())
}

pub(crate) fn commit(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    bytes: Vec<u8>,
    welcome: Option<Vec<u8>>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    crate::across::goes_on(ctx, root_key)?;
    let readers = || reader_accounts(ctx, root_key);
    let before = crate::seats::of(ctx, root_key)?;
    let news =
        crate::across::ends(ctx, root_key)?.map(|ends| (ends, bytes.clone(), welcome.clone()));
    mls_groups::commit::<Legacy>(
        ctx,
        root_key,
        &owner(root_key)?,
        readers,
        PEOPLE,
        bytes,
        welcome,
    )?;
    crate::seats::committed(ctx, root_key, &before)?;
    match news {
        Some((ends, bytes, welcome)) => {
            crate::across::committed(ctx, root_key, ends, bytes, welcome)
        }
        None => Ok(()),
    }
}

pub(crate) fn program_of(root_key: &str) -> Option<String> {
    Resource::of_key(root_key).map(|resource| resource.program)
}

pub(crate) fn group(ctx: &QueryCtx, root_key: &str) -> Result<Option<mls_groups::Group>, Error> {
    let Some(mut group) = mls_groups::group(ctx, root_key)? else {
        return Ok(None);
    };
    if !group.behind {
        let program = owner(root_key)?;
        let standing = mls_groups::standing::<Legacy>(ctx, &program, root_key, &group, &[])?;
        group.behind = standing.left.or(standing.stale).is_some();
    }
    Ok(Some(group))
}

pub(crate) fn group_of(
    ctx: &QueryCtx,
    root_key: &str,
    at: u64,
) -> Result<Option<mls_groups::Group>, Error> {
    match at == generation(ctx, root_key)? {
        true => group(ctx, root_key),
        false => mls_groups::group_at(ctx, root_key, at),
    }
}

fn owner(root_key: &str) -> Result<String, Error> {
    program_of(root_key).ok_or_else(|| invalid(format!("{root_key} names no resource")))
}

pub(crate) fn at_its_epoch(
    key: &str,
    group: &mls_groups::Group,
    mls_message: &[u8],
) -> Result<(), Error> {
    let read = mls_check::application(mls_message)
        .map_err(|refused| invalid(format!("the post is no MLS application message: {refused}")))?;
    if read.group_id != group.group_id {
        return Err(invalid(format!(
            "the post is for another group than {key}'s"
        )));
    }
    if read.epoch != group.epoch {
        return Err(wrong_state(format!(
            "{key} is at epoch {}, not {}: encrypt at the current epoch",
            group.epoch, read.epoch
        )));
    }
    Ok(())
}

pub(crate) fn keep_body(
    ctx: &ExecCtx,
    root_key: String,
    message_id: String,
    mls_message: &Vec<u8>,
) -> Result<(), Error> {
    let Some((_, seq)) = MESSAGE_IDS.get(ctx, &message_id)? else {
        return Err(wrong_state(format!("{message_id} was not written")));
    };
    MLS_BODIES.put(ctx, &(root_key, seq), mls_message);
    Ok(())
}

fn both_hold_a_leaf(
    ctx: &QueryCtx,
    root_key: &str,
    group: &mls_groups::Group,
) -> Result<(), Error> {
    let holds = |account: &AccountNumber| {
        (group.leaves.iter().flatten()).any(|leaf| leaf.account == *account)
    };
    let peers = crate::opened::peers(ctx, root_key)?.unwrap_or_default();
    let Some(account) = peers.into_iter().find(|account| !holds(account)) else {
        return Ok(());
    };
    let seats = mls_groups::offered_seats::<Legacy>(ctx, &owner(root_key)?, account, PEOPLE)?;
    Err(wrong_state(match seats.is_empty() {
        true => format!(
            "account {account} holds no leaf in {root_key} and offers no KeyPackage to add it by, so it would never open this post: wait until it publishes one"
        ),
        false => format!(
            "commit first: account {account} holds no leaf in {root_key}, so it would never open this post"
        ),
    }))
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
    let group = mls_groups::group_of(ctx, &root_key)?;
    crate::across::goes_on(ctx, &root_key)?;
    both_hold_a_leaf(ctx, &root_key, &group)?;
    if group.behind {
        return Err(wrong_state(format!(
            "commit first: {root_key}'s readers or a device of its group moved since its last commit"
        )));
    }
    let device = ctx.env().signer()?;
    let program = owner(&root_key)?;
    let standing = mls_groups::standing::<Legacy>(ctx, &program, &root_key, &group, &device)?;
    if let Some(account) = standing.left {
        return Err(wrong_state(format!(
            "commit first: a key or a device entry of account {account} stopped acting for it since {root_key}'s last commit"
        )));
    }
    if let Some(account) = standing.stale {
        return Err(wrong_state(format!(
            "commit first: account {account}'s leaf in {root_key} is under an account key its device group retired or replaced"
        )));
    }
    let acts = match &generation_id {
        None => mls_groups::holds_leaf(ctx, &device, &root_key),
        Some(_) => standing.acts,
    };
    if !acts {
        return Err(unauthorized(format!(
            "this frame's key holds no leaf of {root_key}'s group it posts as: post from a device a commit added, or as an account leaf from a device of its device group"
        )));
    }
    at_its_epoch(&root_key, &group, &mls_message)?;
    if let Some(generation_id) = generation_id {
        if generation_id.is_empty() {
            return Err(invalid("an account leaf's post carries its generation id"));
        }
        let room = mls_groups::place_at(&root_key, generation(ctx, &root_key)?);
        let at = (room, group.epoch, generation_id);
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
    keep_body(ctx, root_key, message_id, &mls_message)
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

fn device_program(program: &str) -> Result<String, Error> {
    match ::program::is_id(program) {
        true => Ok(program.to_owned()),
        false => Err(invalid(format!("{program} is not a program id"))),
    }
}

pub(crate) fn publish_account_key_packages(
    ctx: &ExecCtx,
    program: &str,
    key_packages: Vec<Vec<u8>>,
    last_resort: Option<Vec<u8>>,
    upload: Vec<u8>,
) -> Result<(), Error> {
    let program = device_program(program)?;
    mls_groups::publish_account_key_packages::<Asked>(
        ctx,
        &program,
        key_packages,
        last_resort,
        upload,
    )?;
    crate::across::published(ctx, &program, ctx.sender_account()?)
}

pub(crate) fn account_pool(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
) -> Result<Option<AccountPool>, Error> {
    mls_groups::account_pool(ctx, &program.to_owned(), account)
}

pub(crate) fn leaf_keys(
    ctx: &QueryCtx,
    program: &str,
    accounts: &[AccountNumber],
) -> Result<Vec<Option<[u8; 32]>>, Error> {
    let program = device_program(program)?;
    let leaves = Legacy::account_leaves(ctx, &program, accounts, &[])?;
    let keys = leaves
        .into_iter()
        .map(|leaf| leaf.and_then(|leaf| leaf.mls_signature_key));
    Ok(keys.collect())
}

pub(crate) fn last_resort(
    ctx: &QueryCtx,
    program: &ProgramId,
    account: AccountNumber,
) -> Result<Option<Vec<u8>>, Error> {
    mls_groups::last_resort::<Legacy>(ctx, program, account)
}

pub(crate) fn pool_uploads(
    ctx: &QueryCtx,
    program: &str,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<(u64, PoolUpload)>, Error> {
    mls_groups::pool_uploads(ctx, &program.to_owned(), account, from, limit)
}

pub(crate) fn archive(
    ctx: &ExecCtx,
    program: &ProgramId,
    (root_key, at): (&str, u64),
    epoch: u64,
    generation: u64,
    devices_epoch: u64,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid("an archive row carries the sealed group state"));
    }
    let room = mls_groups::group_at(ctx, root_key, at)?
        .ok_or_else(|| wrong_state(format!("{root_key} has had no group of generation {at}")))?;
    let leaf = mls_groups::member::<Legacy>(ctx, root_key, &room)?;
    if epoch > room.epoch {
        return Err(invalid(format!(
            "{root_key} is at epoch {}: archive an epoch it has reached",
            room.epoch
        )));
    }
    let device = ctx.env().signer()?;
    let account = leaf.account;
    let Some(devices) = mls_groups::leaf_of::<Legacy>(ctx, program, account, &device)? else {
        return Err(wrong_state(format!(
            "account {account} has no device group yet: one of its devices founds it in identity"
        )));
    };
    if !devices.acts {
        return Err(unauthorized(format!(
            "this frame's key holds no live leaf of account {account}'s device group"
        )));
    }
    if generation != devices.generation {
        return Err(wrong_state(format!(
            "account {account}'s device group is at generation {}: archive under it",
            devices.generation
        )));
    }
    if devices_epoch > devices.epoch {
        return Err(invalid(format!(
            "account {account}'s device group is at epoch {}: seal under an archive key it has reached",
            devices.epoch
        )));
    }
    let row = (mls_groups::place_at(root_key, at), leaf.account, epoch);
    if !ARCHIVE.has(ctx, &row) {
        ARCHIVE.put(ctx, &row, &(generation, devices_epoch, sealed));
    }
    Ok(())
}

pub(crate) fn archived(
    ctx: &QueryCtx,
    root_key: &str,
    at: u64,
    account: AccountNumber,
    from: u64,
    limit: u32,
) -> Result<Vec<ArchiveRow>, Error> {
    let room = mls_groups::place_at(root_key, at);
    let mut range = ARCHIVE.prefix_of(&(room.clone(), account));
    range.start = ARCHIVE.key(&(room, account, from));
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
