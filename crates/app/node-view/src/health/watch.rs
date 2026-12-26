//! The window of blocks shown follows the tip until the reader picks an older one, and owns its read:
//! another window lets the one being read go.
use view::methods::{ChainSlowBlocks, SlowBlocksAsk};

use super::{History, Range, Series, samples};
use crate::log_refused;
use crate::tip::Tip;
use view::prelude::*;

impl History {
    pub(crate) fn follow(&mut self, tip: &Entity<Tip>, cx: &mut Context<Self>) {
        self.tip = Some(tip.clone());
        self.asked = self.data.ready().map(|series| series.range);
        self.following = Some(cx.observe(tip, |history, _, cx| history.read(cx)));
        self.read(cx);
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let Some((range, cadence_ms)) = self.wanted() else {
            return;
        };
        if self.asked == Some(range) {
            return;
        }
        let host = cx.host();
        cx.reread_then(
            self,
            |history| &mut history.data,
            move |history, _| {
                history.asked = Some(range);
                series(host, range, cadence_ms, history.data.ready().cloned())
            },
            Self::read,
            |history, _| history.keep_a_block_selected(),
        );
    }

    fn wanted(&self) -> Option<(Range, u64)> {
        let tip = self.tip.as_ref()?.get();
        let status = tip.status.ready()?;
        Some((Range::for_status(status, self.end), status.block_time_ms))
    }

    fn keep_a_block_selected(&mut self) {
        let Some(series) = self.data.ready() else {
            return;
        };
        let is_there = (series.points.iter()).any(|point| Some(point.height) == self.selected);
        if !is_there {
            self.selected = series.points.last().map(|point| point.height);
        }
    }

    pub(crate) fn is_live(&self) -> bool {
        self.end.is_none()
    }

    pub(crate) fn range(&self) -> Option<Range> {
        let shown = self.data.ready().map(|series| series.range);
        shown.or(self.asked)
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.show(self.end, cx);
    }

    fn show(&mut self, end: Option<u64>, cx: &mut Context<Self>) {
        self.end = end;
        self.asked = None;
        self.data = Reread::default();
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn latest(&mut self, cx: &mut Context<Self>) {
        self.show(None, cx);
    }

    pub(crate) fn older(&mut self, cx: &mut Context<Self>) {
        let older = self.range().and_then(|range| range.first.checked_sub(1));
        if older.is_some() {
            self.show(older, cx);
        }
    }

    pub(crate) fn newer(&mut self, cx: &mut Context<Self>) {
        let (Some(range), Some(height)) = (self.range(), self.height()) else {
            return;
        };
        if range.last < height {
            let next = range.last.saturating_add(u64::from(range.limit - 1));
            self.show(Some(next).filter(|next| *next < height), cx);
        }
    }

    fn height(&self) -> Option<u64> {
        let tip = self.tip.as_ref()?.get();
        tip.status.ready().map(|status| status.height)
    }

    pub(crate) fn select(&mut self, height: Option<u64>, cx: &mut Context<Self>) {
        self.selected = height;
        cx.notify();
    }

    pub(crate) fn point_at(&mut self, pointed: Option<u64>, cx: &mut Context<Self>) {
        let points = self.data.ready().map(|window| window.points.as_slice());
        let height = pointed.zip(points).and_then(|(pointed, points)| {
            points
                .iter()
                .min_by_key(|point| point.height.abs_diff(pointed))
                .map(|point| point.height)
        });
        if self.pointed == height {
            return;
        }
        self.pointed = height;
        if height.is_some() {
            self.selected = height;
        }
        cx.notify();
    }

    pub(crate) fn plotted(&mut self, plot: String, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let drawn_alike = self
            .plots
            .get(&plot)
            .is_some_and(|known| known.size == bounds.size && known.origin.x == bounds.origin.x);
        self.plots.insert(plot, bounds);
        if !drawn_alike {
            cx.notify();
        }
    }
}

/// A window that moved on keeps the blocks it holds, which are final, and asks for those after them,
/// and for the newest it holds once more: the next block's interval is counted from it.
async fn series(
    host: Host,
    range: Range,
    cadence_ms: u64,
    shown: Option<Series>,
) -> Result<Series, Error> {
    let is_shown = shown.is_some();
    let mut points = shown.map_or_else(Vec::new, |series| series.points);
    points.retain(|point| (range.first..=range.last).contains(&point.height));
    let newest = points.last().map(|point| point.height);
    let first = newest.map_or(range.first, |newest| newest + 1);
    let facts = host.ask::<ChainFacts>(FactsAsk {
        before: range.last.checked_add(1),
        limit: newest.map_or(range.limit, |newest| (range.last - newest) as u32 + 1),
    });
    let processing = host.ask::<ChainSlowBlocks>(SlowBlocksAsk {
        since: range.first,
        before: range.last.checked_add(1),
        limit: range.limit,
    });
    let (facts, processing) = futures::join!(facts, processing);
    if let Some(refusal) = facts.as_ref().err().filter(|_| is_shown) {
        log_refused(&host, "the blocks of the node's health", refusal);
    }
    let read = samples(&facts?.blocks).into_iter();
    points.extend(read.filter(|point| (first..=range.last).contains(&point.height)));
    Ok(Series {
        range,
        cadence_ms,
        points,
        processing,
    })
}
