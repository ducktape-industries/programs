//! A reader's independent timeline and thread positions, their unread counts and their unread
//! places.
use crate::state::{
    ANSWERED, HEADS, LISTENING, NOTICES, REPLIES, ROOTS, Stored, newest_first, stored,
};
use crate::{AccountNumber, MsgRow, Principal, listen::followed, notice};
use ::program::{Error, QueryCtx, Range, invalid};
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

    pub fn join(&mut self, other: &ReadPosition) {
        self.since = self.since.max(other.since);
        self.timeline = self.timeline.max(other.timeline).max(self.since);
        for (root, cursor) in &other.threads {
            let held = self.threads.entry(*root).or_insert(*cursor);
            *held = (*held).max(*cursor);
        }
        let since = self.since;
        self.threads.retain(|_, cursor| *cursor > since);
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

fn answered_after(
    ctx: &QueryCtx,
    channel: &String,
    since: u64,
    head: u64,
) -> Result<Vec<(u64, u64)>, Error> {
    let room = ANSWERED.prefix_of(channel);
    let mut start = room.start;
    let mut threads = Vec::new();
    loop {
        let first = ANSWERED.scan(ctx, Range::new(start, room.end.clone()).limit(1))?;
        let Some(((_, author, _), _)) = first.into_iter().next() else {
            break;
        };
        let at = |last: u64| ANSWERED.key(&(channel.clone(), author.clone(), newest_first(last)));
        let answered = ANSWERED.scan(ctx, Range::new(at(head), Some(at(since))))?;
        threads
            .extend((answered.into_iter()).map(|((_, _, last), root)| (root, newest_first(last))));
        match ANSWERED.prefix_of(&(channel.clone(), author)).end {
            Some(next) => start = next,
            None => break,
        }
    }
    Ok(threads)
}

fn unread_seqs(
    ctx: &QueryCtx,
    channel_id: &str,
    position: &ReadPosition,
    head: u64,
    top: u64,
) -> Result<Vec<u64>, Error> {
    let channel = channel_id.to_owned();
    let mut seqs = BTreeSet::new();
    let floor = position.cursor(None);
    if top > floor {
        let at = |seq: u64| ROOTS.key(&(channel.clone(), newest_first(seq)));
        let roots = ROOTS.scan(ctx, Range::new(at(top), Some(at(floor))))?;
        seqs.extend(roots.into_iter().map(|(_, seq)| newest_first(seq)));
    }
    for (root, last) in answered_after(ctx, &channel, position.since, head)? {
        let from = position.cursor(Some(root)).saturating_add(1);
        let to = last.min(top);
        if to < from {
            continue;
        }
        let at = |seq: u64| REPLIES.key(&(channel.clone(), root, seq));
        let replies = REPLIES.scan(ctx, Range::new(at(from), Some(at(to.saturating_add(1)))))?;
        seqs.extend(replies.into_iter().map(|(_, _, seq)| seq));
    }
    Ok(seqs.into_iter().rev().collect())
}

fn unread_rows(
    ctx: &QueryCtx,
    account: AccountNumber,
    channel_id: &str,
    position: &ReadPosition,
    seqs: Vec<u64>,
    want: usize,
    meant_only: bool,
) -> Result<(Vec<Unread>, bool), Error> {
    let channel = channel_id.to_owned();
    let chosen = (account, channel.clone());
    let listening = LISTENING.has(ctx, &chosen);
    let cut = NOTICES.get(ctx, &chosen)?;
    let mut seqs = seqs.into_iter().peekable();
    let mut unread: Vec<Unread> = Vec::new();
    while unread.len() < want {
        let mut rows: Vec<MsgRow> = Vec::new();
        while unread.len() + rows.len() < want {
            let Some(seq) = seqs.next() else {
                break;
            };
            let Some(held) = stored(ctx, &(channel.clone(), seq))? else {
                continue;
            };
            let row = held.row();
            let mine = row.author == Principal::Account(account);
            let unread_row = !row.deleted && !mine && !position.has_read(&row);
            if unread_row {
                rows.push(row);
            }
        }
        if rows.is_empty() {
            break;
        }
        let roots: BTreeSet<u64> = rows.iter().filter_map(|row| row.thread).collect();
        let followed = followed(
            ctx,
            channel.clone(),
            account,
            &roots.into_iter().collect::<Vec<_>>(),
        )?;
        let found = rows.into_iter().map(|row| Unread {
            meant: notice::why(&row, account, &followed, listening, cut, true).is_some(),
            row,
        });
        unread.extend(found.filter(|one| one.meant || !meant_only));
    }
    let more = seqs.peek().is_some();
    Ok((unread, more))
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
            true => {
                let seqs = unread_seqs(ctx, channel, position, to, to)?;
                unread_rows(ctx, account, channel, position, seqs, usize::MAX, false)?.0
            }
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
    meant_only: bool,
) -> Result<PageResponse<UnreadPlace>, Error> {
    let named = match meant_only {
        true => "for-me",
        false => "unreads",
    };
    let listing = page.listing(ctx, abi::encode(&(named, account)))?;
    let budget = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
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
        let top = match start(listing.after(), room)? {
            Start::Skip => continue,
            Start::Head => *head,
            Start::Below(seq) => match seq.checked_sub(1) {
                Some(top) => top,
                None => continue,
            },
        };
        let seqs = unread_seqs(ctx, channel, position, *head, top)?;
        let room_left = budget - taken.len();
        let (found, rest) =
            unread_rows(ctx, account, channel, position, seqs, room_left, meant_only)?;
        let below = found
            .last()
            .map_or(top.saturating_add(1), |oldest| oldest.row.seq);
        taken.extend(found.into_iter().map(|one| (at, one)));
        if taken.len() == budget {
            let more = rest || at + 1 < order.len();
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
