//! The selected block range owns its read; obsolete responses cannot replace it.
use super::{Range, Series, samples};
use crate::Nodes;
use view::prelude::*;

impl Nodes {
    pub(crate) fn read_health(&mut self, cx: &mut Context<Self>) {
        let pending = matches!(
            self.health.data,
            Loadable::Loading(_) | Loadable::Reloading(_, _)
        );
        if pending {
            return;
        }
        let Some(status) = self.status.ready() else {
            return;
        };
        let range = Range::for_status(status, self.health.end);
        let request = (self.generation, range);
        if self.health.wanted == Some(request) {
            return;
        }
        self.health.wanted = Some(request);
        let ask = cx.host().ask::<ChainFacts>(FactsAsk {
            before: range.last.checked_add(1),
            limit: range.limit,
        });
        let processing =
            cx.host()
                .ask::<view::methods::ChainSlowBlocks>(view::methods::SlowBlocksAsk {
                    since: range.first,
                    before: range.last.checked_add(1),
                    limit: range.limit,
                });
        let reading = async move {
            let (facts, processing) = futures::join!(ask, processing);
            facts.map(|page| (page, processing))
        };
        let task = cx.land(reading, move |view, answer, cx| {
            if view.health.wanted != Some(request) {
                return;
            }
            view.health.data = match answer {
                Ok((page, processing)) => {
                    let points: Vec<_> = samples(&page.blocks)
                        .into_iter()
                        .filter(|point| (range.first..=range.last).contains(&point.height))
                        .collect();
                    if !points
                        .iter()
                        .any(|point| Some(point.height) == view.health.selected)
                    {
                        view.health.selected = points.last().map(|point| point.height);
                    }
                    Loadable::Ready(Series {
                        range,
                        points,
                        processing: Some(processing),
                    })
                }
                Err(refusal) => Loadable::Failed(refusal),
            };
            view.read_health(cx);
            cx.notify();
        });
        self.health.data = match self.health.data.take() {
            Loadable::Ready(series) | Loadable::Reloading(series, _) => {
                Loadable::Reloading(series, task)
            }
            _ => Loadable::Loading(task),
        };
    }

    pub(crate) fn health_range(&mut self, end: Option<u64>, cx: &mut Context<Self>) {
        self.health.end = end;
        self.health.wanted = None;
        self.health.data = Loadable::Idle;
        self.read_health(cx);
        cx.notify();
    }
}
