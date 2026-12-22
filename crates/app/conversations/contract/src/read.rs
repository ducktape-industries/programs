//! A reader's independent timeline and thread positions.
use crate::MsgRow;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
