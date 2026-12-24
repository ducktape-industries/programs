//! The rows of the transaction list on screen: those its reader has in sight, or for a list read on
//! by cursor, every page read so far. It holds its own reads, so a list that is left takes its
//! late answers with it.
use std::ops::Range;

use view::prelude::*;

use crate::chain::{self, TxRow};
use crate::load::{Ranged, txs_read};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TxList {
    Block { height: u64, count: usize },
    Window,
    To(String),
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Sight {
    pub(crate) list: Option<TxList>,
    pub(crate) rows: Vec<Range<usize>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lands {
    Among,
    After,
    Instead,
}

type Read = (Vec<TxSummary>, Option<TxPlace>);

pub(crate) struct Txs {
    list: TxList,
    rows: Vec<TxRow>,
    is_read: bool,
    next: Option<TxPlace>,
    in_sight: Vec<Range<usize>>,
    spans: Vec<(TxPlace, TxPlace)>,
    reads: Vec<(TxRange, Task<()>)>,
    failed: Option<String>,
    ranged: Ranged,
}

impl Txs {
    pub(crate) fn new(list: TxList, ranged: Ranged) -> Self {
        Self {
            list,
            rows: Vec::new(),
            is_read: false,
            next: None,
            in_sight: Vec::new(),
            spans: Vec::new(),
            reads: Vec::new(),
            failed: None,
            ranged,
        }
    }

    pub(crate) fn is_of(&self, list: &TxList) -> bool {
        self.list == *list
    }

    pub(crate) fn rows(&self) -> &[TxRow] {
        &self.rows
    }

    pub(crate) fn at(&self, place: TxPlace) -> Option<&TxRow> {
        let found = self
            .rows
            .binary_search_by(|row| place.cmp(&row.place()))
            .ok()?;
        self.rows.get(found)
    }

    pub(crate) fn next(&self) -> Option<TxPlace> {
        self.next
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.is_read && self.next.is_none()
    }

    pub(crate) fn failed(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    pub(crate) fn is_moved_by(&self, rows: &Range<usize>, lacks: bool) -> bool {
        let to_read = lacks && self.reads.is_empty() && self.failed.is_none();
        to_read || !self.in_sight.contains(rows)
    }

    pub(crate) fn newest_in_sight(&self) -> Option<usize> {
        let rows = self.in_sight.last().cloned().unwrap_or_default();
        (rows.start == 0).then_some(rows.len())
    }

    pub(crate) fn shows(&mut self, rows: Vec<Range<usize>>, spans: Vec<(TxPlace, TxPlace)>) {
        self.in_sight = rows;
        self.spans = spans;
    }

    pub(crate) fn read(&mut self, ask: TxRange, lands: Lands, cx: &mut Context<Self>) {
        let is_paging = lands == Lands::After && !self.reads.is_empty();
        let is_out = self.reads.iter().any(|(asked, _)| *asked == ask);
        if is_paging || is_out || self.failed.is_some() {
            return;
        }
        let read = filled(cx.host(), self.ranged.clone(), ask.clone());
        let asked = ask.clone();
        let task = cx.land(read, move |txs, read, cx| {
            txs.reads.retain(|(ask, _)| *ask != asked);
            match read {
                Ok(read) => txs.take(read, lands),
                Err(refusal) => txs.failed = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        self.reads.push((ask, task));
    }

    pub(crate) fn read_instead(&mut self, ask: TxRange, cx: &mut Context<Self>) {
        self.reads.clear();
        self.failed = None;
        self.read(ask, Lands::Instead, cx);
    }

    pub(crate) fn rest(&mut self) {
        self.reads.clear();
        self.failed = None;
        self.in_sight.clear();
    }

    fn take(&mut self, (rows, next): Read, lands: Lands) {
        let rows = rows.into_iter().map(chain::summary_row);
        match lands {
            Lands::Among => self.merge(rows),
            Lands::After => self.rows.extend(rows),
            Lands::Instead => self.rows = rows.collect(),
        }
        self.next = next;
        self.is_read = true;
    }

    fn merge(&mut self, rows: impl Iterator<Item = TxRow>) {
        for row in rows {
            let place = row.place();
            if let Err(at) = self.rows.binary_search_by(|held| place.cmp(&held.place())) {
                self.rows.insert(at, row);
            }
        }
        let spans = &self.spans;
        self.rows.retain(|row| {
            let place = row.place();
            spans
                .iter()
                .any(|(newest, oldest)| *oldest <= place && place <= *newest)
        });
    }
}

async fn filled(host: Host, ranged: Ranged, ask: TxRange) -> Result<Read, Error> {
    let wanted = ask.limit as usize;
    let mut range = ask;
    let mut rows = Vec::new();
    loop {
        let page = txs_read(host.clone(), ranged.clone(), range.clone()).await?;
        rows.extend(page.txs);
        let is_filled = rows.len() >= wanted;
        match page.next {
            Some(next) if !is_filled => {
                range.before = Some(next);
                range.limit = u32::try_from(wanted - rows.len()).unwrap_or(u32::MAX);
            }
            next => return Ok((rows, next)),
        }
    }
}
