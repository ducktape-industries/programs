//! The notices as the device holds them, the newest first, with the lines they are drawn in, and the
//! time their ages are told at.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use view::methods::{HeldNotice, HeldNotices};
use view::prelude::*;

use crate::folds::{self, Fold, Line};

pub(crate) struct Held {
    rows: Vec<HeldNotice>,
    lines: Vec<Line>,
    /// The folds whose reader has what they hold in sight.
    open: BTreeSet<Fold>,
    pub(crate) list: ListState,
    /// Something was said of it: until then nobody knows whether there is a notice at all.
    is_heard: bool,
    /// The next item says every notice there is.
    is_whole_next: bool,
}

impl Default for Held {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            lines: Vec::new(),
            open: BTreeSet::new(),
            list: ListState::new(0, ListAlignment::Top, px(0.)),
            is_heard: false,
            is_whole_next: true,
        }
    }
}

impl Held {
    pub(crate) fn begins_again(&mut self) {
        self.is_whole_next = true;
    }

    pub(crate) fn hear(&mut self, item: HeldNotices) {
        let drawn = self.drawn();
        match std::mem::take(&mut self.is_whole_next) {
            true => self.rows = item.put,
            false => {
                let is_put = |row: &HeldNotice| item.put.iter().any(|put| put.id == row.id);
                let rows = std::mem::take(&mut self.rows).into_iter();
                let stay = rows.filter(|row| !item.gone.contains(&row.id) & !is_put(row));
                self.rows = stay.collect();
                self.rows.extend(item.put);
            }
        }
        self.rows.sort_by_key(|row| Reverse((row.at, row.id)));
        self.lay(&drawn);
        self.is_heard = true;
    }

    /// Shows what the fold of the notice `id` holds, or puts it out of sight again.
    pub(crate) fn fold(&mut self, id: u64) {
        let notice = self.rows.iter().find(|row| row.id == id);
        let Some(fold) = notice.and_then(Fold::of) else {
            return;
        };
        let drawn = self.drawn();
        if !self.open.remove(&fold) {
            self.open.insert(fold);
        }
        self.lay(&drawn);
    }

    /// Lays the lines anew, the list keeping its place among those of the notices `drawn` until now.
    fn lay(&mut self, drawn: &[u64]) {
        self.lines = folds::lines(&self.rows, &self.open);
        self.list.follow_from_top(drawn, &self.drawn());
    }

    fn drawn(&self) -> Vec<u64> {
        self.lines
            .iter()
            .map(|line| self.rows[line.at].id)
            .collect()
    }

    pub(crate) fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub(crate) fn is_heard(&self) -> bool {
        self.is_heard
    }

    pub(crate) fn rows(&self) -> &[HeldNotice] {
        &self.rows
    }

    pub(crate) fn unread(&self) -> usize {
        self.rows.iter().filter(|row| !row.read).count()
    }

    /// Whether the reader is done with any: with what they read, unless it still waits for them.
    pub(crate) fn has_done(&self) -> bool {
        self.done().next().is_some()
    }

    pub(crate) fn done(&self) -> impl Iterator<Item = u64> {
        let done = self.rows.iter().filter(|row| row.read & !row.waits);
        done.map(|row| row.id)
    }

    pub(crate) fn first_in_sight(&self) -> usize {
        self.list.logical_scroll_top().item_ix
    }
}

/// The device's clock, which each notice's `at` was read off, moved on as the chain's time moves:
/// where the two differ, an age is told by the one the notice was dated with. In milliseconds.
#[derive(Clone, Copy, Default)]
pub(crate) struct Clock {
    said: u64,
    chain: Option<u64>,
    now: u64,
}

impl Clock {
    pub(crate) fn at(seconds: u64) -> Self {
        let said = seconds.saturating_mul(1_000);
        Self {
            said,
            chain: None,
            now: said,
        }
    }

    pub(crate) fn now(self) -> u64 {
        self.now
    }

    /// The time once the chain is at `time`; none before the device said its own, or where this is the
    /// first of the chain's times heard since.
    pub(crate) fn moved_to(&mut self, time: u64) -> Option<u64> {
        if self.said == 0 {
            return None;
        }
        let first = *self.chain.get_or_insert(time);
        let now = self.said.saturating_add(time.saturating_sub(first));
        let moved = now > self.now;
        self.now = self.now.max(now);
        moved.then_some(self.now)
    }
}
