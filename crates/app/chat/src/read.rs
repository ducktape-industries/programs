//! A reader's independent timeline and thread positions, their unread counts and their unread
//! places.
use crate::state::{HEADS, LISTENING, NOTICES, Stored, stored, stored_between};
use crate::{AccountNumber, MsgRow, listen::followed, notice};
use ::program::{Error, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use store::{PageRequest, PageResponse};

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
)]
pub struct ReadPosition {
    pub since: u64,
    pub timeline: u64,
    pub threads: BTreeMap<u64, u64>,
}

impl ReadPosition {
    pub fn at(since: u64) -> Self {
        Self {
            since,
            timeline: since,
            threads: BTreeMap::new(),
        }
    }

    pub fn cursor(&self, thread: Option<u64>) -> u64 {
        match thread {
            None => self.timeline.max(self.since),
            Some(root) => self
                .threads
                .get(&root)
                .copied()
                .unwrap_or(self.since)
                .max(self.since),
        }
    }

    pub fn has_read(&self, row: &MsgRow) -> bool {
        row.seq <= self.cursor(row.thread)
    }

    pub fn advance_through<'a>(&mut self, rows: impl Iterator<Item = &'a MsgRow>) {
        let mut rows: Vec<_> = rows.filter(|row| row.seq > self.since).collect();
        rows.sort_unstable_by_key(|row| row.seq);
        for row in rows {
            if row.seq <= self.since {
                continue;
            }
            let next_read = row.seq == self.since.saturating_add(1) && self.has_read(row);
            if !next_read {
                break;
            }
            self.since = row.seq;
        }
        self.timeline = self.timeline.max(self.since);
        self.threads.retain(|_, cursor| *cursor > self.since);
    }

    pub fn advance(&mut self, thread: Option<u64>, to: u64) -> bool {
        let cursor = match thread {
            None => &mut self.timeline,
            Some(root) => self.threads.entry(root).or_insert(self.since),
        };
        let moved = to > *cursor;
        *cursor = (*cursor).max(to);
        moved
    }
}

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
pub struct ReadCount {
    pub channel_id: String,
    pub to: u64,
    pub unread: u64,
    pub meant: u64,
}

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
pub struct UnreadPlace {
    pub channel_id: String,
    pub thread: Option<u64>,
    pub root: Option<MsgRow>,
    pub unread: u64,
    pub meant: u64,
    pub first: u64,
    pub newest: u64,
    pub rows: Vec<MsgRow>,
}

struct Unread {
    row: MsgRow,
    meant: bool,
}

fn unread_in(
    ctx: &QueryCtx,
    account: AccountNumber,
    channel_id: &str,
    position: &ReadPosition,
) -> Result<(u64, Vec<Unread>), Error> {
    let channel = channel_id.to_owned();
    let head = HEADS
        .get(ctx, &channel)?
        .unwrap_or(position.since)
        .max(position.since);
    let rows: Vec<MsgRow> = match head > position.since {
        true => stored_between(ctx, &channel, position.since + 1, head + 1)?
            .into_iter()
            .map(Stored::row)
            .collect(),
        false => Vec::new(),
    };
    let roots: BTreeSet<u64> = rows.iter().filter_map(|row| row.thread).collect();
    let followed = followed(
        ctx,
        channel.clone(),
        account,
        &roots.into_iter().collect::<Vec<_>>(),
    )?;
    let chosen = (account, channel);
    let listening = LISTENING.has(ctx, &chosen);
    let cut = NOTICES.get(ctx, &chosen)?;
    let unread = rows
        .into_iter()
        .filter(|row| {
            !row.deleted
                && row.author != crate::Principal::Account(account)
                && !position.has_read(row)
        })
        .map(|row| Unread {
            meant: notice::why(&row, account, &followed, listening, cut).is_some(),
            row,
        })
        .collect();
    Ok((head, unread))
}

fn tally(unread: &[Unread]) -> (u64, u64) {
    let meant = unread.iter().filter(|one| one.meant).count();
    (unread.len() as u64, meant as u64)
}

pub(crate) fn counts(
    ctx: &QueryCtx,
    account: AccountNumber,
    rooms: &[(String, ReadPosition)],
) -> Result<Vec<ReadCount>, Error> {
    let mut counts = Vec::new();
    for (channel, position) in rooms {
        let (to, unread) = unread_in(ctx, account, channel, position)?;
        let (unread, meant) = tally(&unread);
        counts.push(ReadCount {
            channel_id: channel.clone(),
            to,
            unread,
            meant,
        });
    }
    Ok(counts)
}

fn place_key(newest: u64, channel: &str, thread: Option<u64>) -> Vec<u8> {
    let mut key = (u64::MAX - newest).to_be_bytes().to_vec();
    key.extend(abi::encode(&(channel, thread)));
    key
}

pub(crate) fn places(
    ctx: &QueryCtx,
    account: AccountNumber,
    rooms: &[(String, ReadPosition)],
    rows: u32,
    page: &PageRequest,
) -> Result<PageResponse<UnreadPlace>, Error> {
    let scope = abi::encode(&("unreads", account));
    let listing = page.listing(ctx, scope.clone())?;
    let after = page.open(&scope)?.map(|cursor| cursor.after);
    let want = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let mut found = Vec::new();
    for (channel, position) in rooms {
        let (_, unread) = unread_in(ctx, account, channel, position)?;
        let mut by_place: BTreeMap<Option<u64>, Vec<Unread>> = BTreeMap::new();
        for one in unread {
            by_place.entry(one.row.thread).or_default().push(one);
        }
        for (thread, unread) in by_place {
            let newest = unread.iter().map(|one| one.row.time).max().unwrap_or(0);
            let key = place_key(newest, channel, thread);
            let past_cursor = after.as_ref().is_none_or(|after| key > *after);
            if past_cursor {
                found.push((key, channel.clone(), thread, newest, unread));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.truncate(want.saturating_add(1));
    let shown = usize::try_from(rows).unwrap_or(usize::MAX);
    let mut answered = Vec::new();
    for (key, channel_id, thread, newest, unread) in found {
        let root = match thread {
            Some(root) => stored(ctx, &(channel_id.clone(), root))?.map(Stored::row),
            None => None,
        };
        let (count, meant) = tally(&unread);
        let first = unread.first().map(|one| one.row.seq).unwrap_or_default();
        let skipped = unread.len().saturating_sub(shown);
        let rows = unread
            .into_iter()
            .skip(skipped)
            .map(|one| one.row)
            .collect();
        let place = UnreadPlace {
            channel_id,
            thread,
            root,
            unread: count,
            meant,
            first,
            newest,
            rows,
        };
        answered.push((key, place));
    }
    Ok(listing.reply(answered))
}
