//! The asks still open for each account they are put to, in rooms the account may answer in: an ask
//! is open for an addressee from when it names them until its asker closes it, they dismiss it or
//! they reply in its thread with anything but an ask back to its asker, kept by oldest open ask.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{PageRequest, PageResponse};

use crate::reader::Reader;
use crate::state::{
    ASK_THREADS, CHANNELS, OPEN_ASKS, REPLIES, Stored, WAITING_SINCE, message, messages, stored,
};
use crate::{AccountNumber, MsgRow, Principal, asking, rules};

/// One thread holding asks still open for an account: its open asks, the message before each, and
/// its newest messages since.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct AskPlace {
    pub channel_id: String,
    pub thread: u64,
    pub root: Option<MsgRow>,
    pub asks: Vec<MsgRow>,
    pub since: u64,
    pub rows: Vec<MsgRow>,
}

pub(crate) fn posted(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let root = row.thread.unwrap_or(row.seq);
    let replier = match (&row.author, row.thread) {
        (Principal::Account(replier), Some(_)) => Some(*replier),
        _ => None,
    };
    if let Some(replier) = replier.filter(|_| row.notice().is_none()) {
        close(ctx, replier, row, root)?;
    }
    open(ctx, row, root, &put_to(row))
}

pub(crate) fn edited(ctx: &ExecCtx, old: &MsgRow, row: &MsgRow) -> Result<(), Error> {
    let root = row.thread.unwrap_or(row.seq);
    let (before, after) = (put_to(old), put_to(row));
    let dropped: Vec<AccountNumber> = (before.iter().copied())
        .filter(|to| !after.contains(to))
        .collect();
    let added: Vec<AccountNumber> = (after.iter().copied())
        .filter(|to| !before.contains(to))
        .collect();
    forget(ctx, row, root, &dropped)?;
    open(ctx, row, root, &added)
}

pub(crate) fn deleted(ctx: &ExecCtx, old: &MsgRow) -> Result<(), Error> {
    let root = old.thread.unwrap_or(old.seq);
    forget(ctx, old, root, &put_to(old))
}

pub(crate) fn put_to(row: &MsgRow) -> Vec<AccountNumber> {
    asking::read(&row.blocks)
        .map(|ask| ask.to)
        .unwrap_or_default()
}

fn may_answer(ctx: &QueryCtx, channel_id: &str, addressee: AccountNumber) -> Result<bool, Error> {
    let Some(room) = CHANNELS.get(ctx, &channel_id.to_owned())? else {
        return Ok(false);
    };
    Ok(rules::writable(ctx, &room, &Principal::Account(addressee)).is_ok())
}

fn open(ctx: &ExecCtx, row: &MsgRow, root: u64, to: &[AccountNumber]) -> Result<(), Error> {
    for addressee in to.iter().copied() {
        let asks_themself = row.author == Principal::Account(addressee);
        if asks_themself {
            continue;
        }
        if !may_answer(ctx, &row.channel_id, addressee)? {
            continue;
        }
        let key = (addressee, row.channel_id.clone(), root, row.seq);
        OPEN_ASKS.put(ctx, &key, &row.time);
        rewait(ctx, addressee, &row.channel_id, root)?;
    }
    Ok(())
}

fn forget(ctx: &ExecCtx, row: &MsgRow, root: u64, to: &[AccountNumber]) -> Result<(), Error> {
    for addressee in to.iter().copied() {
        OPEN_ASKS.remove(ctx, &(addressee, row.channel_id.clone(), root, row.seq));
        rewait(ctx, addressee, &row.channel_id, root)?;
    }
    Ok(())
}

fn close(ctx: &ExecCtx, replier: AccountNumber, reply: &MsgRow, root: u64) -> Result<(), Error> {
    let asked_back = put_to(reply);
    let thread = (replier, reply.channel_id.clone(), root);
    let mut answered = Vec::new();
    for (key, _) in OPEN_ASKS.scan(ctx, OPEN_ASKS.prefix_of(&thread))? {
        let (_, channel_id, _, seq) = &key;
        let asker = message(ctx, channel_id, *seq)?.author;
        let asks_the_asker_back =
            matches!(asker, Principal::Account(number) if asked_back.contains(&number));
        if !asks_the_asker_back {
            OPEN_ASKS.remove(ctx, &key);
            answered.push(*seq);
        }
    }
    crate::answers::note(ctx, replier, reply, root, &answered)?;
    rewait(ctx, replier, &reply.channel_id, root)
}

pub(crate) fn dismiss(
    ctx: &ExecCtx,
    account: AccountNumber,
    channel_id: String,
    seq: u64,
) -> Result<(), Error> {
    let ask = message(ctx, &channel_id, seq)?;
    let root = ask.thread.unwrap_or(ask.seq);
    let key = (account, channel_id, root, seq);
    if OPEN_ASKS.get(ctx, &key)?.is_none() {
        return Ok(());
    }
    OPEN_ASKS.remove(ctx, &key);
    rewait(ctx, account, &key.1, root)
}

pub(crate) fn close_for_everyone_asked(
    ctx: &ExecCtx,
    channel_id: String,
    seq: u64,
) -> Result<(), Error> {
    let ask = message(ctx, &channel_id, seq)?;
    let root = ask.thread.unwrap_or(ask.seq);
    forget(ctx, &ask, root, &put_to(&ask))
}

fn rewait(
    ctx: &ExecCtx,
    addressee: AccountNumber,
    channel_id: &str,
    root: u64,
) -> Result<(), Error> {
    let thread = (addressee, channel_id.to_owned(), root);
    if let Some(since) = ASK_THREADS.get(ctx, &thread)? {
        WAITING_SINCE.remove(ctx, &(addressee, since, channel_id.to_owned(), root));
        ASK_THREADS.remove(ctx, &thread);
    }
    let open = OPEN_ASKS.scan(ctx, OPEN_ASKS.prefix_of(&thread))?;
    if let Some(since) = open.iter().map(|(_, time)| *time).min() {
        ASK_THREADS.put(ctx, &thread, &since);
        WAITING_SINCE.insert(ctx, &(addressee, since, channel_id.to_owned(), root));
    }
    Ok(())
}

pub(crate) fn places(
    ctx: &QueryCtx,
    reader: &Reader,
    account: AccountNumber,
    rows: u32,
    page: &PageRequest,
) -> Result<PageResponse<AskPlace>, Error> {
    let waiting = WAITING_SINCE.range_of(ctx, &account, page)?;
    let mut places = Vec::new();
    for (_, since, channel_id, root) in waiting.items {
        let shown = reader.may_read(ctx, &channel_id)? && may_answer(ctx, &channel_id, account)?;
        if !shown {
            continue;
        }
        let thread = (account, channel_id.clone(), root);
        let open = OPEN_ASKS.scan(ctx, OPEN_ASKS.prefix_of(&thread))?;
        let asks = messages(
            ctx,
            open.into_iter()
                .map(|((_, _, _, seq), _)| (channel_id.clone(), seq)),
        )?;
        let first = asks.iter().map(|ask| ask.seq).min().unwrap_or(root);
        let newest = REPLIES
            .prefix_of(&(channel_id.clone(), root))
            .reverse()
            .limit(u64::from(rows));
        let mut since_first: Vec<u64> = (REPLIES.scan(ctx, newest)?.into_iter())
            .map(|(_, _, seq)| seq)
            .filter(|seq| *seq > first)
            .collect();
        let asked = |seq: &u64| asks.iter().any(|ask| ask.seq == *seq);
        for ask in &asks {
            let mut replies_before = REPLIES.prefix_of(&(channel_id.clone(), root));
            replies_before.end = Some(REPLIES.key(&(channel_id.clone(), root, ask.seq)));
            let nearest = REPLIES.scan(ctx, replies_before.reverse().limit(1))?;
            let nearest = nearest.into_iter().map(|(_, _, seq)| seq);
            since_first.extend(nearest.filter(|seq| !asked(seq)));
        }
        since_first.sort_unstable();
        since_first.dedup();
        let rows = messages(
            ctx,
            since_first.into_iter().map(|seq| (channel_id.clone(), seq)),
        )?;
        places.push(AskPlace {
            root: stored(ctx, &(channel_id.clone(), root))?.map(Stored::row),
            channel_id,
            thread: root,
            asks,
            since,
            rows,
        });
    }
    Ok(PageResponse {
        height: waiting.height,
        items: places,
        next: waiting.next,
    })
}
