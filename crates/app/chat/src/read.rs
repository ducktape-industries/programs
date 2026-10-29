//! A reader's independent timeline and thread positions, their unread counts and their unread
//! places.
use crate::state::{HEADS, LISTENING, NOTICES, Stored, stored, stored_between};
use crate::{AccountNumber, MsgRow, listen::followed, notice};
use ::program::{Error, QueryCtx, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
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

fn head_of(ctx: &QueryCtx, channel_id: &str, position: &ReadPosition) -> Result<u64, Error> {
    let head = HEADS.get(ctx, &channel_id.to_owned())?;
    Ok(head.unwrap_or(position.since).max(position.since))
}

fn unread_between(
    ctx: &QueryCtx,
    account: AccountNumber,
    channel_id: &str,
    position: &ReadPosition,
    lo: u64,
    hi: u64,
) -> Result<Vec<Unread>, Error> {
    let channel = channel_id.to_owned();
    let rows: Vec<MsgRow> = stored_between(ctx, &channel, lo, hi.saturating_add(1))?
        .into_iter()
        .map(Stored::row)
        .collect();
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
    Ok(unread)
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
        let to = head_of(ctx, channel, position)?;
        let unread = match to > position.since {
            true => unread_between(ctx, account, channel, position, position.since + 1, to)?,
            false => Vec::new(),
        };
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

fn room_key(newest: u64, channel: &str) -> Vec<u8> {
    let mut key = (u64::MAX - newest).to_be_bytes().to_vec();
    key.extend(abi::encode(&channel));
    key
}

enum Start {
    Skip,
    Head,
    Below(u64),
}

fn start(after: Option<&[u8]>, room: &[u8]) -> Result<Start, Error> {
    let Some(after) = after else {
        return Ok(Start::Head);
    };
    let cut = &after[..after.len().min(room.len())];
    match room.cmp(cut) {
        Ordering::Less => Ok(Start::Skip),
        Ordering::Greater => Ok(Start::Head),
        Ordering::Equal => {
            let seq = <[u8; 8]>::try_from(&after[cut.len()..])
                .map_err(|_| invalid("an unreads cursor names no seq"))?;
            Ok(Start::Below(u64::from_be_bytes(seq)))
        }
    }
}

pub(crate) fn places(
    ctx: &QueryCtx,
    account: AccountNumber,
    rooms: &[(String, ReadPosition)],
    rows: u32,
    page: &PageRequest,
) -> Result<PageResponse<UnreadPlace>, Error> {
    let listing = page.listing(ctx, abi::encode(&("unreads", account)))?;
    let budget = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let chunk = listing.limit();
    let mut order = Vec::new();
    for (channel, position) in rooms {
        let head = head_of(ctx, channel, position)?;
        if head <= position.since {
            continue;
        }
        let held = stored(ctx, &(channel.clone(), head))?;
        let time = held.map_or(0, |held| held.row().time);
        order.push((room_key(time, channel), channel, position, head));
    }
    order.sort_by(|a, b| a.0.cmp(&b.0));
    let mut taken: Vec<(usize, Unread)> = Vec::new();
    let mut next = None;
    for (at, (room, channel, position, head)) in order.iter().enumerate() {
        let mut below = match start(listing.after(), room)? {
            Start::Skip => continue,
            Start::Head => head.saturating_add(1),
            Start::Below(seq) => seq,
        };
        let floor = position.since + 1;
        while below > floor && taken.len() < budget {
            let lo = below.saturating_sub(chunk).max(floor);
            let mut found = unread_between(ctx, account, channel, position, lo, below - 1)?;
            found.reverse();
            let room_left = budget - taken.len();
            let filled = found.len() >= room_left;
            found.truncate(room_left);
            below = match (filled, found.last()) {
                (true, Some(oldest)) => oldest.row.seq,
                _ => lo,
            };
            taken.extend(found.into_iter().map(|one| (at, one)));
        }
        if taken.len() == budget {
            let more = below > floor || at + 1 < order.len();
            next = more.then(|| [room.as_slice(), &below.to_be_bytes()].concat());
            break;
        }
    }
    let mut grouped: Vec<(usize, Option<u64>, Vec<Unread>)> = Vec::new();
    let mut slots: BTreeMap<(usize, Option<u64>), usize> = BTreeMap::new();
    for (at, one) in taken {
        let thread = one.row.thread;
        let slot = *slots.entry((at, thread)).or_insert_with(|| {
            grouped.push((at, thread, Vec::new()));
            grouped.len() - 1
        });
        grouped[slot].2.push(one);
    }
    let shown = usize::try_from(rows).unwrap_or(usize::MAX);
    let mut items = Vec::new();
    for (at, thread, unread) in grouped {
        let channel_id = order[at].1.clone();
        let root = match thread {
            Some(root) => stored(ctx, &(channel_id.clone(), root))?.map(Stored::row),
            None => None,
        };
        let (count, meant) = tally(&unread);
        let first = unread.last().map_or(0, |one| one.row.seq);
        let newest = unread.iter().map(|one| one.row.time).max().unwrap_or(0);
        let mut rows: Vec<MsgRow> = unread.into_iter().take(shown).map(|one| one.row).collect();
        rows.reverse();
        items.push(UnreadPlace {
            channel_id,
            thread,
            root,
            unread: count,
            meant,
            first,
            newest,
            rows,
        });
    }
    Ok(listing.page(items, next))
}
