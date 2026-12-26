//! The rows of a list that stand: each is lowered once, sent, and stands as it was sent until what
//! it was drawn from moves. A frame lowers the rows that moved: those on screen first, and the next
//! frame all the others, so it costs what moved and a move is over in two frames.
use std::any::Any;
use std::ops::Range;
use std::rc::Rc;

use gpui::{Pixels, Size};

use crate::context::AppState;
use crate::measured::Read;
use crate::scopes::Held;
use crate::{slots, wire};

/// Which rows of a list draw something else than they were last drawn with, by their numbers now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowsMoved {
    All,
    Rows(Vec<usize>),
}

/// What a row that stands was lowered with: what lives as long as it stands, what it is lowered
/// again for once it moves, and the render it was lowered in.
pub(crate) struct Stood {
    pub journal: slots::Journal,
    pub held: Held,
    pub watched: Vec<Read>,
    pub fitted: Vec<Read>,
    pub render: u64,
}

struct Row {
    stood: Option<Stood>,
    is_due: bool,
}

impl Row {
    fn unsent() -> Self {
        Self {
            stood: None,
            is_due: true,
        }
    }
}

/// The rows a list holds, `first` the number of the first of them; what became of those the host
/// has, told it in the next frame; whether some that moved were left for that frame; and what they
/// were all last drawn from.
#[derive(Default)]
pub(crate) struct KeptRows {
    first: usize,
    rows: Vec<Row>,
    gone: Vec<Range<usize>>,
    let_go: Vec<Stood>,
    some_wait: bool,
    pub reads: Option<Rc<dyn Any>>,
}

impl KeptRows {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn some_wait(&self) -> bool {
        self.some_wait
    }

    fn range(&self) -> Range<usize> {
        self.first..self.first + self.rows.len()
    }

    fn take(&mut self, at: Range<usize>) {
        let above = self.rows[..at.start].iter();
        let sent_above = above.filter(|row| row.stood.is_some()).count();
        let taken = self.rows.drain(at).filter_map(|row| row.stood);
        let already = self.let_go.len();
        self.let_go.extend(taken);
        let sent = self.let_go.len() - already;
        if sent > 0 {
            self.gone.push(sent_above..sent_above + sent);
        }
    }

    pub fn take_all(&mut self) {
        self.take(0..self.rows.len());
    }

    pub fn splice(&mut self, old: Range<usize>, count: usize) {
        let held = self.range();
        if old.start >= held.end {
            return;
        }
        if old.end <= held.start {
            self.first = held.start - old.len() + count;
            return;
        }
        let (from, to) = (old.start.max(held.start), old.end.min(held.end));
        self.take(from - held.start..to - held.start);
        if old.start < held.start {
            self.first = old.start + count;
            return;
        }
        let at = old.start - held.start;
        self.rows.splice(at..at, (0..count).map(|_| Row::unsent()));
    }

    pub fn hold(&mut self, range: Range<usize>) {
        let held = self.range();
        let is_apart = (range.end <= held.start) | (range.start >= held.end);
        if is_apart {
            self.take_all();
            self.first = range.start;
            self.rows.extend(range.map(|_| Row::unsent()));
            return;
        }
        let kept = held.len() - held.end.saturating_sub(range.end);
        self.take(kept..held.len());
        self.take(0..range.start.saturating_sub(held.start));
        let above = held.start.saturating_sub(range.start);
        self.rows.splice(0..0, (0..above).map(|_| Row::unsent()));
        let below = range.end.saturating_sub(held.end);
        self.rows.extend((0..below).map(|_| Row::unsent()));
        self.first = range.start;
    }

    /// The host has none of its rows any more.
    pub fn is_unsent(&mut self) {
        self.let_go
            .extend(self.rows.drain(..).filter_map(|row| row.stood));
        self.gone.clear();
        self.reads = None;
    }

    pub fn lets_go(&mut self, slots: &slots::Context) {
        for stood in self.let_go.drain(..) {
            slots::let_go(slots, &stood.journal);
        }
    }

    pub fn all_are_due(&mut self) {
        self.rows.iter_mut().for_each(|row| row.is_due = true);
    }

    pub fn moved(&mut self, moved: RowsMoved, app: &AppState) {
        match moved {
            RowsMoved::All => self.all_are_due(),
            RowsMoved::Rows(rows) => {
                for index in rows {
                    let at = index.checked_sub(self.first);
                    if let Some(row) = at.and_then(|at| self.rows.get_mut(at)) {
                        row.is_due = true;
                    }
                }
            }
        }
        for row in &mut self.rows {
            let watched = row.stood.iter().flat_map(|stood| &stood.watched);
            row.is_due |= { watched }.any(|read| read.has_moved_in(app));
        }
    }

    pub fn stand_at(&self, size: Size<Pixels>) -> bool {
        self.rows.iter().all(|row| row.stands_at(size))
    }

    /// Whether any is due at `size`.
    pub fn resized(&mut self, size: Size<Pixels>) -> bool {
        let mut some_are = false;
        for row in &mut self.rows {
            row.is_due |= !row.stands_at(size);
            some_are |= row.is_due;
        }
        some_are
    }

    /// The rows to lower now, in order, and whether others wait: every one the host lacks or shows,
    /// and the rest with them where they are no more than `beside`, else in the next frame, whatever
    /// moves in it.
    pub fn due(&mut self, on_screen: &Range<usize>, beside: usize) -> (Vec<usize>, bool) {
        let mut now = Vec::new();
        let mut waits = Vec::new();
        for (index, row) in (self.first..).zip(&self.rows) {
            let cannot_wait = row.stood.is_none() | on_screen.contains(&index);
            match (row.is_due, cannot_wait) {
                (false, _) => {}
                (true, true) => now.push(index),
                (true, false) => waits.push(index),
            }
        }
        let all_go = now.is_empty() | (waits.len() <= beside) | self.some_wait;
        self.some_wait = !all_go;
        if all_go {
            now.append(&mut waits);
            now.sort_unstable();
        }
        (now, self.some_wait)
    }

    /// The row `index` is lowered anew: what it stood with, the host's until it is told otherwise.
    pub fn lowers(&mut self, index: usize) -> Option<Stood> {
        self.rows[index - self.first].stood.take()
    }

    pub fn stands(&mut self, index: usize, stood: Stood) {
        let is_due = stood.held.commands;
        self.some_wait |= is_due;
        self.rows[index - self.first] = Row {
            stood: Some(stood),
            is_due,
        };
    }

    pub fn at(&self, index: usize) -> Option<&Stood> {
        self.rows.get(index - self.first)?.stood.as_ref()
    }

    pub fn is_due(&self, index: usize) -> bool {
        self.rows[index - self.first].is_due
    }

    pub fn take_gone(&mut self) -> Vec<Range<usize>> {
        std::mem::take(&mut self.gone)
    }
}

impl Row {
    fn stands_at(&self, size: Size<Pixels>) -> bool {
        let fitted = self.stood.iter().flat_map(|stood| &stood.fitted);
        { fitted }.all(|read| read.stands_at(size))
    }
}

/// What a frame says of a list some of whose rows stand: the list by its path, what became of its
/// rows, and in a debug build every row that stands lowered again.
pub(crate) struct SentRows {
    pub path: Vec<wire::ElementIdWire>,
    pub rows: wire::Rows,
    pub looked_again: Vec<(usize, wire::Node)>,
}
