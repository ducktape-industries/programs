//! What the explorer reads whatever page is open: the head and the window it pulls (`chain.status`,
//! `chain.facts`), the validators and the programs role; and the rows of the transaction list on
//! show, asked for the ranges its last draw showed.
use std::cell::Ref;
use std::ops::Range;

use view::prelude::*;

use crate::account::OpenAccount;
use crate::chain::TxRow;
use crate::decode::ago;
use crate::state::Route;
use crate::txs::{Lands, Sight, TxList, Txs, reaching};
use crate::{Explorer, LEAST_LIST, WINDOW, queries};

fn rows_fit(cx: &App) -> usize {
    cx.measure(|size| (size.height / crate::ui::ROW_H).ceil().max(1.) as usize)
}

impl Explorer {
    pub(crate) fn read_all(&mut self, cx: &mut Context<Self>) {
        if let Some(txs) = &self.txs {
            txs.update(cx, |txs, _| txs.rest());
        }
        self.read_head(cx);
        self.read_validators(cx);
        self.read_network(cx);
        self.ask_page(cx);
    }

    pub(crate) fn at_head(&mut self, head: Head, cx: &mut Context<Self>) {
        // a kernel older than `Version::Told` lands a change without a write to
        // the programs role, whose live heads then say nothing: the head that
        // reaches its height reads the roster again
        if let Loadable::Ready(network) = &*self.network
            && network
                .changes
                .iter()
                .any(|change| change.height > network.height && change.height <= head.height)
        {
            self.network.ask_anew();
            self.read_network(cx);
        }
        match &self.status {
            Loadable::Ready(_) | Loadable::Reloading(_, _) => {
                let was = self.now();
                if head.height > self.head.height {
                    self.head = head;
                }
                match self.shows_window() {
                    true => self.pull(cx),
                    false if self.reads_otherwise(was) => cx.notify(),
                    false => {}
                }
            }
            _ => self.read_head(cx),
        }
    }

    pub(crate) fn shows_window(&self) -> bool {
        let Some(newest) = self.chain.top() else {
            return true;
        };
        match self.pages.top() {
            Route::Overview | Route::Blocks | Route::Transactions(_) => true,
            Route::Block(height) => *height >= newest,
            Route::Tx { .. }
            | Route::Accounts
            | Route::Account(_)
            | Route::Programs
            | Route::Program(_) => false,
        }
    }

    fn reads_otherwise(&self, was: u64) -> bool {
        let now = self.now();
        let is_aged = |time: u64| ago(was, time) != ago(now, time);
        match self.pages.top() {
            Route::Block(height) => self.block(*height).is_some_and(|block| is_aged(block.time)),
            Route::Tx { height, position } => {
                let place = TxPlace {
                    height: *height,
                    position: *position,
                };
                self.tx_page(place)
                    .is_some_and(|page| page.get().tx().is_some_and(|tx| is_aged(tx.time)))
            }
            Route::Account(number) => self
                .account_page(*number)
                .is_some_and(|page| page.get().reads_otherwise(was, now)),
            Route::Programs | Route::Program(_) => self.counts_blocks(),
            Route::Overview | Route::Blocks | Route::Transactions(_) | Route::Accounts => false,
        }
    }

    pub(crate) fn read_head(&mut self, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ChainStatus>(());
        if self.status.ready().is_some() {
            self.rereading_status = Some(cx.land(ask, |view, status, cx| match status {
                Ok(status) => {
                    if view.status.ready() != Some(&status) {
                        view.status = Loadable::Ready(status);
                        cx.notify();
                    }
                    view.pull(cx);
                }
                Err(refusal) => cx.log_refused("the node's status", &refusal),
            }));
        } else if !self.status.is_loading() {
            cx.load(self, ask, |view| &mut view.status);
        }
        if self.chain.failed.is_some() {
            self.pull(cx);
        }
    }

    pub(crate) fn read_validators(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.validators,
            |_, reading| queries::validators(reading.host()),
            Self::read_validators,
        );
    }

    pub(crate) fn read_network(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.network,
            |_, reading| queries::network(reading.host()),
            Self::read_network,
        );
    }

    pub(crate) fn read_built(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.built,
            |_, reading| queries::built(reading.host()),
            Self::read_built,
        );
    }

    pub(crate) fn show_newest(&mut self, cx: &mut Context<Self>) {
        if let Some(page) = &self.open_account {
            page.update(cx, OpenAccount::show_newest);
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub(crate) fn pull(&mut self, cx: &mut Context<Self>) {
        if self.pulling.is_some() {
            return;
        }
        let head = self
            .status
            .ready()
            .map(|status| status.height.max(self.head.height));
        let (before, lacking) = match (self.chain.top(), head) {
            (None, _) => (None, WINDOW),
            (Some(top), Some(head)) if head > top => (
                None,
                usize::try_from(head - top).map_or(WINDOW, |new| new.min(WINDOW)),
            ),
            _ if !self.chain.complete && self.chain.blocks.len() < WINDOW => (
                self.chain.blocks.last().map(|block| block.height),
                WINDOW - self.chain.blocks.len(),
            ),
            _ => return,
        };
        let limit = lacking as u32;
        let (host, top, ranged) = (cx.host(), self.chain.top(), self.ranged.clone());
        let read = async move {
            let mut page =
                facts_read(host.clone(), ranged.clone(), FactsAsk { before, limit }).await?;
            let Some(top) = top.filter(|_| before.is_none()) else {
                return Ok(page);
            };
            let newest = page.blocks.first().map_or(top, |block| block.height);
            while let Some(oldest) = page.blocks.last().map(|block| block.height)
                && oldest > top + 1
                && newest.saturating_sub(top) <= WINDOW as u64
            {
                let below = facts_read(
                    host.clone(),
                    ranged.clone(),
                    FactsAsk {
                        before: Some(oldest),
                        limit: u32::try_from(oldest - top - 1).unwrap_or(u32::MAX),
                    },
                )
                .await?;
                match below.blocks.last() {
                    None => break,
                    Some(block) if block.height >= oldest => {
                        page.blocks.clear();
                        break;
                    }
                    Some(_) => {}
                }
                page.listed_from = below.listed_from;
                page.blocks.extend(below.blocks);
            }
            Ok::<_, Error>(page)
        };
        self.pulling =
            Some(
                cx.land(read, move |view, page, cx| {
                    view.pulling = None;
                    match page {
                        Ok(page) => {
                            let was = (view.chain.top(), view.chain.blocks.len());
                            view.chain.land(before, page);
                            if let (
                                Loadable::Ready(status) | Loadable::Reloading(status, _),
                                Some(top),
                            ) = (&mut view.status, view.chain.blocks.first())
                                && top.height > status.height
                            {
                                status.height = top.height;
                                status.tip = top.id;
                            }
                            if view.chain.top() != was.0 {
                                view.follow_newest(cx);
                            }
                            if (view.chain.top(), view.chain.blocks.len()) != was {
                                view.pull(cx);
                            }
                        }
                        Err(refusal) => view.chain.failed = Some(design::sentence(&refusal)),
                    }
                    cx.notify();
                }),
            );
    }

    pub(crate) fn place_at(&self, list: &TxList, index: usize) -> Option<TxPlace> {
        match list {
            TxList::Block { height, count } => {
                let position = count.checked_sub(index + 1)?;
                Some(TxPlace {
                    height: *height,
                    position: position as u32,
                })
            }
            TxList::Window => self.chain.place(index),
            TxList::To(_) => Some(self.shown_at(list, index)?.place()),
        }
    }

    pub(crate) fn txs_of(&self, list: &TxList) -> Option<Ref<'_, Txs>> {
        let txs = self.txs.as_ref()?.get();
        txs.is_of(list).then_some(txs)
    }

    pub(crate) fn shown_at(&self, list: &TxList, index: usize) -> Option<Ref<'_, TxRow>> {
        let place = match list {
            TxList::To(_) => None,
            TxList::Block { .. } | TxList::Window => Some(self.place_at(list, index)?),
        };
        let row = Ref::filter_map(self.txs_of(list)?, |txs| match place {
            Some(place) => txs.at(place),
            None => txs.rows().get(index),
        });
        row.ok()
    }

    pub(crate) fn shown_read(&self, list: &TxList) -> usize {
        self.txs_of(list).map_or(0, |txs| txs.rows().len())
    }

    pub(crate) fn shown_ended(&self, list: &TxList) -> bool {
        self.txs_of(list).is_some_and(|txs| txs.has_ended())
    }

    pub(crate) fn shown_count(&self, list: &TxList, cx: &App) -> usize {
        match list {
            TxList::Block { count, .. } => *count,
            TxList::Window => self.chain.transactions(),
            TxList::To(_) => {
                let more = match self.shown_ended(list) {
                    true => 0,
                    false => rows_fit(cx),
                };
                self.shown_read(list) + more
            }
        }
    }

    pub(crate) fn shown_failed(&self, list: &TxList) -> Option<String> {
        let txs = self.txs_of(list)?;
        txs.failed().map(str::to_owned)
    }

    pub(crate) fn draw_begins(&self) {
        self.sight.note(|sight| {
            *sight = Sight::default();
            false
        });
    }

    pub(crate) fn drew(&self, list: &TxList, rows: Range<usize>) {
        let is_news = self.txs_of(list).is_none_or(|txs| {
            let lacks = match list {
                TxList::To(_) => rows.end > txs.rows().len() && !txs.has_ended(),
                TxList::Block { .. } | TxList::Window => !self.holds(list, &rows),
            };
            txs.is_moved_by(&rows, lacks)
        });
        self.sight.note(|sight| {
            sight.list = Some(list.clone());
            sight.rows.push(rows);
            is_news
        });
    }

    fn holds(&self, list: &TxList, rows: &Range<usize>) -> bool {
        let mut rows = rows.clone();
        rows.all(|index| self.shown_at(list, index).is_some())
    }

    pub(crate) fn want(&mut self, sight: Sight, cx: &mut Context<Self>) {
        let Some(list) = sight.list else {
            return;
        };
        if self.txs_of(&list).is_none() {
            let (of, ranged) = (list.clone(), self.ranged.clone());
            self.txs = Some(cx.new(|_| Txs::new(of, ranged)));
            cx.notify();
        }
        let above = self.chain.top();
        let lands = |ask: &TxRange| match (&list, ask.before, above) {
            (TxList::Block { .. } | TxList::Window, _, _) => Lands::Among,
            (TxList::To(_), None, Some(above)) => Lands::Instead { above },
            (TxList::To(_), _, _) => Lands::After,
        };
        let spans = sight.rows.iter().filter_map(|rows| self.span(&list, rows));
        let spans: Vec<_> = spans.collect();
        let asks = sight
            .rows
            .iter()
            .filter_map(|rows| self.range_ask(&list, rows, cx));
        let asks: Vec<TxRange> = asks.collect();
        let Some(txs) = &self.txs else {
            return;
        };
        txs.update(cx, |txs, cx| {
            txs.shows(sight.rows, spans);
            for ask in asks {
                let lands = lands(&ask);
                txs.read(ask, lands, cx);
            }
        });
    }

    fn span(&self, list: &TxList, rows: &Range<usize>) -> Option<(TxPlace, TxPlace)> {
        let last = rows.end.checked_sub(1)?;
        Some((self.place_at(list, rows.start)?, self.place_at(list, last)?))
    }

    fn range_ask(&self, list: &TxList, rows: &Range<usize>, cx: &App) -> Option<TxRange> {
        if rows.is_empty() {
            return None;
        }
        if let TxList::To(program) = list {
            let txs = self.txs_of(list)?;
            let wanted = rows.end.saturating_sub(txs.rows().len());
            let nothing_more = wanted == 0 || txs.has_ended();
            if nothing_more {
                return None;
            }
            return Some(TxRange {
                before: txs.next(),
                oldest: self.chain.bottom()?,
                target: Some(program.clone()),
                limit: reaching(wanted.max(rows_fit(cx)), 0),
            });
        }
        if self.holds(list, rows) {
            return None;
        }
        let newest = self.place_at(list, rows.start)?;
        let oldest = self.place_at(list, rows.end - 1)?;
        Some(TxRange {
            before: Some(TxPlace {
                height: newest.height,
                position: newest.position + 1,
            }),
            oldest: oldest.height,
            target: None,
            limit: reaching(rows.len(), newest.height - oldest.height + 1),
        })
    }

    pub(crate) fn follow_newest(&mut self, cx: &mut Context<Self>) {
        let Route::Transactions(Some(program)) = self.pages.top().clone() else {
            return;
        };
        let Some(txs) = &self.txs else {
            return;
        };
        let is_on_show = txs.get().is_of(&TxList::To(program));
        if is_on_show {
            let (chain, first, fit) = (&self.chain, self.first_in_sight(cx), rows_fit(cx));
            txs.update(cx, |txs, cx| txs.follow(chain, first, fit, cx));
        }
    }

    fn first_in_sight(&self, cx: &App) -> usize {
        let list = match design::one_page(LEAST_LIST, cx) {
            true => &self.phone_rows,
            false => &self.scroll,
        };
        list.logical_scroll_top_index()
    }
}

pub(crate) type Ranged = std::rc::Rc<std::cell::Cell<Option<bool>>>;

async fn ranges_hosted(host: &Host, ranged: &Ranged) -> bool {
    if let Some(known) = ranged.get() {
        return known;
    }
    let listed = host.hosted().await.is_none_or(|hosted| {
        hosted.has(<ChainFacts as Method>::KIND) && hosted.has(<ChainTxs as Method>::KIND)
    });
    ranged.set(Some(listed));
    listed
}

pub(crate) async fn facts_read(
    host: Host,
    ranged: Ranged,
    ask: FactsAsk,
) -> Result<FactsPage, Error> {
    if ranges_hosted(&host, &ranged).await {
        match host.ask::<ChainFacts>(ask.clone()).await {
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => ranged.set(Some(false)),
            answered => return answered,
        }
    }
    let page = host
        .ask::<ChainBlocks>(BlockPage {
            before: ask.before,
            limit: ask.limit,
            most: 0,
        })
        .await?;
    Ok(FactsPage {
        blocks: page.blocks.iter().map(view::ranges::facts_of).collect(),
        listed_from: page.listed_from,
    })
}

pub(crate) async fn txs_read(host: Host, ranged: Ranged, range: TxRange) -> Result<TxPage, Error> {
    if ranges_hosted(&host, &ranged).await {
        match host.ask::<ChainTxs>(range.clone()).await {
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => ranged.set(Some(false)),
            answered => return answered,
        }
    }
    let page = host
        .ask::<ChainBlocks>(BlockPage {
            before: range.before.map(|place| match place.position {
                0 => place.height,
                _ => place.height.saturating_add(1),
            }),
            limit: range.limit.saturating_add(1),
            most: 0,
        })
        .await?;
    let mut blocks = page.blocks;
    blocks.reverse();
    Ok(view::ranges::tx_page(&blocks, &range))
}
