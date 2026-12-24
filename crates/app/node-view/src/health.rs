//! Block facts interpreted as measured health, preserving gaps and unknown intervals.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use view::methods::Facts;
use view::prelude::*;

use crate::tip::Tip;

pub(crate) mod processing;
mod watch;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub(crate) height: u64,
    pub(crate) time: u64,
    pub(crate) transactions: u32,
    pub(crate) interval_ms: Option<u64>,
}

impl Sample {
    pub(crate) fn transactions_per_second(&self) -> Option<f64> {
        self.interval_ms
            .map(|interval| self.transactions as f64 * 1000. / interval as f64)
    }
}

pub(crate) fn samples(facts: &[Facts]) -> Vec<Sample> {
    let mut ordered: Vec<_> = facts.iter().collect();
    ordered.sort_by_key(|block| block.height);
    ordered.dedup_by_key(|block| block.height);
    ordered
        .iter()
        .enumerate()
        .map(|(index, block)| {
            let interval_ms = index.checked_sub(1).and_then(|previous| {
                let previous = ordered[previous];
                let consecutive = previous.height.checked_add(1) == Some(block.height);
                let linked = previous.id == block.parent;
                let adjacent = consecutive && linked;
                if !adjacent {
                    return None;
                }
                block.time.checked_sub(previous.time).filter(|ms| *ms > 0)
            });
            Sample {
                height: block.height,
                time: block.time,
                transactions: block.txs,
                interval_ms,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct History {
    end: Option<u64>,
    pub(crate) selected: Option<u64>,
    pub(crate) data: Reread<Series>,
    #[serde(skip)]
    pub(crate) pointed: Option<u64>,
    #[serde(skip)]
    pub(crate) plots: HashMap<String, Bounds<Pixels>>,
    #[serde(skip)]
    pub(crate) came: design::Arrivals<u64>,
    #[serde(skip)]
    asked: Option<Range>,
    #[serde(skip)]
    tip: Option<Entity<Tip>>,
    #[serde(skip)]
    following: Option<Subscription>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Series {
    pub(crate) range: Range,
    pub(crate) cadence_ms: u64,
    pub(crate) points: Vec<Sample>,
    pub(crate) processing: Result<view::methods::SlowBlocksPage, Error>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Range {
    pub(crate) first: u64,
    pub(crate) last: u64,
    pub(crate) limit: u32,
}

impl Range {
    pub(crate) fn for_status(status: &NodeStatus, end: Option<u64>) -> Self {
        let count = status.epoch_length.clamp(1, u64::from(u32::MAX - 1));
        let last = end.unwrap_or(status.height).min(status.height);
        Self {
            first: last.saturating_sub(count - 1),
            last,
            limit: (count as u32) + 1,
        }
    }
}
