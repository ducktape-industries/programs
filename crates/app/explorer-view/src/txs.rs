//! The rows of the transaction list on screen: those its reader has in sight, or for a list read on
//! by cursor, every page read so far. It holds its own reads, so a list that is left takes its
//! late answers with it.
use std::ops::Range;

use view::prelude::*;

use crate::chain::{self, Chain, TxRow};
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
    Above,
    Instead { above: u64 },
}

impl Lands {
    fn is_a_page(self) -> bool {
        matches!(self, Lands::After | Lands::Instead { .. })
    }
}

type Read = (Vec<TxSummary>, Option<TxPlace>);

pub(crate) struct Txs {
    list: TxList,
    rows: Vec<TxRow>,
    is_read: bool,
    next: Option<TxPlace>,
    in_sight: Vec<Range<usize>>,
    spans: Vec<(TxPlace, TxPlace)>,
    followed: Option<u64>,
    reads: Vec<(TxRange, Lands, Task<()>)>,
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
            followed: None,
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
        let to_read = lacks && !self.is_reading() && self.failed.is_none();
        to_read || !self.in_sight.contains(rows)
    }

    fn is_reading(&self) -> bool {
        self.reads
            .iter()
            .any(|(_, lands, _)| *lands != Lands::Above)
    }

    fn newest_in_sight(&self, first_in_sight: usize) -> Option<usize> {
        let drawn = self.in_sight.last().cloned().unwrap_or_default();
        let is_at_top = drawn.is_empty() || first_in_sight == 0;
        is_at_top.then_some(drawn.end)
    }

    pub(crate) fn shows(&mut self, rows: Vec<Range<usize>>, spans: Vec<(TxPlace, TxPlace)>) {
        self.in_sight = rows;
        self.spans = spans;
    }

    pub(crate) fn read(&mut self, ask: TxRange, lands: Lands, cx: &mut Context<Self>) {
        let is_paging = lands.is_a_page() && self.is_reading();
        let is_out = self.reads.iter().any(|(asked, ..)| *asked == ask);
        if is_paging || is_out || self.failed.is_some() {
            return;
        }
        if let Lands::Instead { above } = lands {
            self.followed = Some(above);
        }
        let read = filled(cx.host(), self.ranged.clone(), ask.clone());
        let asked = ask.clone();
        let task = cx.land(read, move |txs, read, cx| {
            txs.reads.retain(|(ask, ..)| *ask != asked);
            match read {
                Ok(read) => txs.take(read, lands),
                Err(refusal) => {
                    txs.followed = None;
                    txs.failed = Some(design::sentence(&refusal));
                }
            }
            cx.notify();
        });
        self.reads.push((ask, lands, task));
    }

    pub(crate) fn follow(
        &mut self,
        chain: &Chain,
        first_in_sight: usize,
        rows_fit: usize,
        cx: &mut Context<Self>,
    ) {
        let TxList::To(program) = self.list.clone() else {
            return;
        };
        let (Some(top), Some(oldest)) = (chain.top(), chain.bottom()) else {
            return;
        };
        let Some(in_sight) = self.newest_in_sight(first_in_sight) else {
            self.followed = None;
            return;
        };
        let Some(followed) = self.followed.filter(|followed| *followed >= oldest) else {
            self.reads.clear();
            self.failed = None;
            let ask = TxRange {
                before: None,
                oldest,
                target: Some(program),
                limit: reaching(in_sight.max(rows_fit), 0),
            };
            return self.read(ask, Lands::Instead { above: top }, cx);
        };
        self.followed = Some(top);
        self.rows.retain(|row| row.height >= oldest);
        let added = chain.transactions_above(followed);
        if added == 0 {
            return;
        }
        let ask = TxRange {
            before: Some(TxPlace {
                height: top + 1,
                position: 0,
            }),
            oldest: followed + 1,
            target: Some(program),
            limit: reaching(added, top - followed),
        };
        self.read(ask, Lands::Above, cx);
    }

    pub(crate) fn rest(&mut self) {
        self.reads.clear();
        self.failed = None;
        self.followed = None;
        self.in_sight.clear();
    }

    fn take(&mut self, (rows, next): Read, lands: Lands) {
        if let Lands::Instead { above } = lands {
            self.rows.retain(|row| row.height > above);
        }
        self.insert(rows.into_iter().map(chain::summary_row));
        match lands {
            Lands::Above => return,
            Lands::Among => self.drop_out_of_sight(),
            Lands::After | Lands::Instead { .. } => {}
        }
        self.next = next;
        self.is_read = true;
    }

    fn insert(&mut self, rows: impl Iterator<Item = TxRow>) {
        for row in rows {
            let place = row.place();
            if let Err(at) = self.rows.binary_search_by(|held| place.cmp(&held.place())) {
                self.rows.insert(at, row);
            }
        }
    }

    fn drop_out_of_sight(&mut self) {
        let spans = &self.spans;
        self.rows.retain(|row| {
            let place = row.place();
            spans
                .iter()
                .any(|(newest, oldest)| *oldest <= place && place <= *newest)
        });
    }
}

pub(crate) fn reaching(rows: usize, blocks: u64) -> u32 {
    let rows = u32::try_from(rows).unwrap_or(u32::MAX);
    rows.max(u32::try_from(blocks).unwrap_or(u32::MAX))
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
                range.limit = range.limit.saturating_mul(2);
            }
            next => return Ok((rows, next)),
        }
    }
}
