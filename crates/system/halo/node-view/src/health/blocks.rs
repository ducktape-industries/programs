//! One window of blocks and its read: the newest blocks, which move on with the tip, or an older
//! window, which rests where it is. Another window is another entity, so leaving one lets its read go.
use node_wire::tells::{self, SlowBlocksAsk};
use serde::{Deserialize, Serialize};
use view::prelude::*;

use super::{Range, Series, samples};
use crate::log_refused;
use crate::tip::Tip;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Blocks {
    /// The last block of an older window; the newest blocks have none.
    end: Option<u64>,
    read: Reread<Series>,
    #[serde(skip)]
    pub(crate) came: design::Arrivals<u64>,
    #[serde(skip)]
    asked: Option<Range>,
    #[serde(skip)]
    tip: Option<Entity<Tip>>,
    #[serde(skip)]
    following: Option<Subscription>,
}

impl Blocks {
    pub(crate) fn up_to(end: u64) -> Self {
        Self {
            end: Some(end),
            ..Self::default()
        }
    }

    pub(crate) fn follow(&mut self, tip: &Entity<Tip>, cx: &mut Context<Self>) {
        self.tip = Some(tip.clone());
        self.asked = self.read.ready().map(|series| series.range);
        self.following = Some(cx.observe(tip, |blocks, _, cx| blocks.ask(cx)));
        self.ask(cx);
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some((range, cadence_ms)) = self.wanted() else {
            return;
        };
        if self.asked == Some(range) {
            return;
        }
        let host = match self.follows_the_tip() {
            true => cx.host().at_heads(),
            false => cx.host(),
        };
        cx.reread(
            self,
            |blocks| &mut blocks.read,
            move |blocks, _| {
                blocks.asked = Some(range);
                series(host, range, cadence_ms, blocks.read.ready().cloned())
            },
            Self::ask,
        );
    }

    fn wanted(&self) -> Option<(Range, u64)> {
        let tip = self.tip.as_ref()?.get();
        let status = tip.status.ready()?;
        Some((Range::for_status(status, self.end), status.block_time_ms))
    }

    pub(crate) fn try_again(&mut self, cx: &mut Context<Self>) {
        cx.host().ask_refused_anew();
        self.asked = None;
        self.read.try_anew();
        self.ask(cx);
    }

    pub(crate) fn series(&self) -> Option<&Series> {
        self.read.ready()
    }

    /// Why the window cannot be shown. It stands while the reader has it tried again.
    pub(crate) fn refusal(&self) -> Option<&Error> {
        self.read.unread()
    }

    /// Whether the reader has the window, or the processing it was read without, tried again.
    pub(crate) fn is_tried(&self) -> bool {
        self.read.is_tried()
    }

    pub(crate) fn is_to_come(&self) -> bool {
        self.series().is_none() && self.refusal().is_none()
    }

    pub(crate) fn range(&self) -> Option<Range> {
        self.asked
    }

    pub(crate) fn follows_the_tip(&self) -> bool {
        self.end.is_none()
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
    let processing = host.ask::<Tells<tells::SlowBlocks>>(SlowBlocksAsk {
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
        processing: processing.map(Into::into),
    })
}
