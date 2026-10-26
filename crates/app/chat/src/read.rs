//! A reader's independent timeline and thread positions, and their unread counts.
use crate::state::{HEADS, LISTENING, NOTICES, Stored, stored_between};
use crate::{AccountNumber, MsgRow, listen::followed, notice};
use ::program::{Error, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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

pub(crate) fn counts(
    ctx: &QueryCtx,
    account: AccountNumber,
    rooms: &[(String, ReadPosition)],
) -> Result<Vec<ReadCount>, Error> {
    let mut counts = Vec::new();
    for (channel, position) in rooms {
        let head = HEADS
            .get(ctx, channel)?
            .unwrap_or(position.since)
            .max(position.since);
        let rows: Vec<MsgRow> = match head > position.since {
            true => stored_between(ctx, channel, position.since + 1, head + 1)?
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
        let chosen = (account, channel.clone());
        let listening = LISTENING.has(ctx, &chosen);
        let cut = NOTICES.get(ctx, &chosen)?;
        let mut count = ReadCount {
            channel_id: channel.clone(),
            to: head,
            unread: 0,
            meant: 0,
        };
        for row in rows {
            let unread = !row.deleted
                && row.author != crate::Principal::Account(account)
                && !position.has_read(&row);
            if !unread {
                continue;
            }
            count.unread += 1;
            count.meant +=
                u64::from(notice::why(&row, account, &followed, listening, cut).is_some());
        }
        counts.push(count);
    }
    Ok(counts)
}
