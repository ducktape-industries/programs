//! What the History shows: the newest blocks or an older window of them, and the block picked in it.
//! The newest are read whichever is shown. The window drawn stands until the one asked for is read.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use view::prelude::*;

use super::Blocks;
use crate::Told;
use crate::tip::Tip;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct History {
    older: Told<Blocks>,
    pub(crate) picked: Option<u64>,
    #[serde(skip)]
    newest: Told<Blocks>,
    #[serde(skip)]
    stood: Told<Blocks>,
    #[serde(skip)]
    pub(crate) plots: HashMap<String, Bounds<Pixels>>,
    #[serde(skip)]
    tip: Told<Tip>,
    #[serde(skip)]
    hearing_newest: Option<Subscription>,
    #[serde(skip)]
    hearing_older: Option<Subscription>,
}

fn attached<T>(read: Option<&T>) -> &T {
    read.expect("what is read of the node is made as the view attaches")
}

impl History {
    pub(crate) fn follow(
        &mut self,
        newest: &Entity<Blocks>,
        tip: &Entity<Tip>,
        cx: &mut Context<Self>,
    ) {
        self.newest = Some(newest.clone());
        self.tip = Some(tip.clone());
        self.hearing_newest = Some(cx.observe(newest, |history, _, cx| history.landed(cx)));
        if let Some(older) = self.older.clone() {
            self.hear(&older, cx);
        }
    }

    fn hear(&mut self, older: &Entity<Blocks>, cx: &mut Context<Self>) {
        self.hearing_older = Some(cx.observe(older, |history, _, cx| history.landed(cx)));
        let tip = attached(self.tip.as_ref());
        older.update(cx, |blocks, cx| blocks.follow(tip, cx));
    }

    pub(crate) fn asked_for(&self) -> &Entity<Blocks> {
        let shown = self.older.as_ref().or(self.newest.as_ref());
        attached(shown)
    }

    pub(crate) fn drawn(&self) -> &Entity<Blocks> {
        self.stood.as_ref().unwrap_or(self.asked_for())
    }

    pub(crate) fn is_answered(&self) -> bool {
        !self.drawn().get().is_to_come()
    }

    pub(crate) fn is_coming(&self) -> bool {
        self.stood.is_some() && self.asked_for().get().is_to_come()
    }

    /// Whether the newest blocks are drawn with none of them picked, where Latest leads.
    pub(crate) fn is_at_the_latest(&self) -> bool {
        self.is_live() && self.picked.is_none()
    }

    pub(crate) fn is_live(&self) -> bool {
        self.older.is_none()
    }

    pub(crate) fn has_older(&self) -> bool {
        let range = self.asked_for().get().range();
        range.is_some_and(|range| range.first > 0)
    }

    fn landed(&mut self, cx: &mut Context<Self>) {
        let picked = {
            let asked = self.asked_for().get();
            let Some(series) = asked.series() else {
                return;
            };
            let is_held = |height: &u64| series.points.iter().any(|held| held.height == *height);
            self.picked.filter(is_held)
        };
        if self.stood.take().is_some() || picked != self.picked {
            self.picked = picked;
            cx.notify();
        }
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.asked_for().clone().update(cx, Blocks::try_again);
    }

    fn show(&mut self, end: Option<u64>, cx: &mut Context<Self>) {
        let drawn = self.drawn().clone();
        self.stood = drawn.get().series().is_some().then_some(drawn.clone());
        self.older = end.map(|end| cx.new(|_| Blocks::up_to(end)));
        self.hearing_older = None;
        self.picked = None;
        if let Some(older) = self.older.clone() {
            self.hear(&older, cx);
        }
        self.landed(cx);
        cx.notify();
    }

    pub(crate) fn latest(&mut self, cx: &mut Context<Self>) {
        self.show(None, cx);
    }

    pub(crate) fn older(&mut self, cx: &mut Context<Self>) {
        let range = self.asked_for().get().range();
        let older = range.and_then(|range| range.first.checked_sub(1));
        if older.is_some() {
            self.show(older, cx);
        }
    }

    pub(crate) fn newer(&mut self, cx: &mut Context<Self>) {
        let range = self.asked_for().get().range();
        let (Some(range), Some(height)) = (range, self.height()) else {
            return;
        };
        if !self.is_live() {
            let next = range.last.saturating_add(u64::from(range.limit - 1));
            self.show(Some(next).filter(|next| *next < height), cx);
        }
    }

    fn height(&self) -> Option<u64> {
        let tip = self.tip.as_ref()?.get();
        tip.status.ready().map(|status| status.height)
    }

    /// Picks the block nearest `height` of those drawn.
    pub(crate) fn pick(&mut self, height: u64, cx: &mut Context<Self>) {
        let nearest = self.drawn().get().series().and_then(|series| {
            let heights = series.points.iter().map(|point| point.height);
            heights.min_by_key(|held| held.abs_diff(height))
        });
        if self.picked != nearest {
            self.picked = nearest;
            cx.notify();
        }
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
