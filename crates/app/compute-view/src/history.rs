//! The chosen provider's load over time from its kept beats (resources `Beats`): each sample's
//! nodes with the runs on each, read over a range and extended as the chain passes a stretch.
use crate::{Node, loads_of, nodes_of};
use resources::{Logged, OfferId};
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub const POINTS: u64 = 240;

/// How far back the history reaches, in blocks at the chain's one-second cadence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    /// The last hour.
    Hour,
    /// The last day.
    #[default]
    Day,
    /// The last week.
    Week,
}

impl Range {
    pub const ALL: [Range; 3] = [Range::Hour, Range::Day, Range::Week];

    pub fn blocks(self) -> u64 {
        match self {
            Range::Hour => 3_600,
            Range::Day => 86_400,
            Range::Week => 604_800,
        }
    }

    pub fn stretch(self) -> u64 {
        self.blocks() / POINTS
    }

    pub fn key(self) -> &'static str {
        match self {
            Range::Hour => "hour",
            Range::Day => "day",
            Range::Week => "week",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Range::Hour => "1 hour",
            Range::Day => "24 hours",
            Range::Week => "7 days",
        }
    }
}

/// One kept beat: its block and time, each node's readings, and how many runs ran on each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub height: u64,
    pub time: u64,
    pub nodes: Vec<Node>,
    pub runs_on: Vec<(String, u64)>,
    pub runs: u64,
}

pub fn sample_of(logged: Logged) -> Sample {
    let nodes = nodes_of(&logged.readings);
    let loads = loads_of(&logged.readings);
    let mut runs_on: Vec<(String, u64)> = Vec::new();
    for node in loads.values().filter_map(|(node, _)| node.clone()) {
        match runs_on.iter_mut().find(|(name, _)| *name == node) {
            Some((_, count)) => *count += 1,
            None => runs_on.push((node, 1)),
        }
    }
    Sample {
        height: logged.height,
        time: logged.time,
        nodes,
        runs_on,
        runs: loads.len() as u64,
    }
}

/// A sample's load on its nodes, or on one of them: each share in use, in percent, and its runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub cpu: Option<f64>,
    pub memory: Option<f64>,
    pub storage: Option<f64>,
    pub runs: u64,
}

pub fn load(sample: &Sample, node: Option<&str>) -> Load {
    let picked: Vec<&Node> = sample
        .nodes
        .iter()
        .filter(|seen| node.is_none_or(|node| seen.name == node))
        .collect();
    let share = |used: fn(&Node) -> u64, whole: fn(&Node) -> u64| {
        let whole: u64 = picked.iter().map(|node| whole(node)).sum();
        let used: u64 = picked.iter().map(|node| used(node)).sum();
        (whole > 0).then(|| used as f64 * 100. / whole as f64)
    };
    let runs = match node {
        None => sample.runs,
        Some(node) => sample
            .runs_on
            .iter()
            .filter(|(name, _)| name == node)
            .map(|(_, count)| *count)
            .sum(),
    };
    Load {
        cpu: share(|node| node.cpu_used_m, |node| node.cpu_m),
        memory: share(|node| node.memory_used, |node| node.memory),
        storage: share(|node| node.disk_used, |node| node.disk),
        runs,
    }
}

/// The bytes the picked nodes received and sent each second since the sample before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub received: f64,
    pub sent: f64,
}

fn moved(then: &Node, now: &Node) -> Option<(u64, u64)> {
    let received = now.network_received?.checked_sub(then.network_received?)?;
    let sent = now.network_sent?.checked_sub(then.network_sent?)?;
    Some((received, sent))
}

pub fn traffic(samples: &[Sample], node: Option<&str>) -> Vec<(u64, Traffic)> {
    samples
        .windows(2)
        .filter_map(|pair| {
            let (before, after) = (&pair[0], &pair[1]);
            let elapsed = after.time.saturating_sub(before.time);
            let seconds = (elapsed > 0).then_some(elapsed as f64 / 1_000.)?;
            let deltas: Option<Vec<(u64, u64)>> = after
                .nodes
                .iter()
                .filter(|now| node.is_none_or(|node| now.name == node))
                .filter(|now| now.network_received.is_some())
                .map(|now| {
                    let then = before.nodes.iter().find(|then| then.name == now.name)?;
                    moved(then, now)
                })
                .collect();
            let deltas = deltas?;
            let received: u64 = deltas.iter().map(|(received, _)| received).sum();
            let sent: u64 = deltas.iter().map(|(_, sent)| sent).sum();
            let rate = Traffic {
                received: received as f64 / seconds,
                sent: sent as f64 / seconds,
            };
            (!deltas.is_empty()).then_some((after.time, rate))
        })
        .collect()
}

/// An offer's samples over a range, read up to block `to`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Series {
    pub offer: (u64, String),
    pub range: Range,
    pub to: u64,
    pub samples: Vec<Sample>,
}

impl Series {
    pub fn due(&self, offer: &(u64, String), range: Range, tip: u64) -> bool {
        let same = self.offer == *offer && self.range == range;
        !same || tip >= self.to + range.stretch()
    }
}

pub async fn read(
    host: &Host,
    offer: (u64, String),
    range: Range,
    tip: u64,
    shown: Option<Series>,
) -> Result<Series, Error> {
    let fresh = tip.saturating_sub(range.blocks());
    let kept = shown.filter(|series| {
        let same = series.offer == offer && series.range == range;
        same && (fresh..=tip).contains(&series.to)
    });
    let (from, mut samples) =
        kept.map_or((fresh, Vec::new()), |series| (series.to, series.samples));
    let points = (tip - from) / range.stretch();
    if points == 0 {
        return Ok(Series {
            offer,
            range,
            to: from,
            samples,
        });
    }
    let to = from + points * range.stretch();
    let asked = resources::ask::Beats {
        offer: OfferId {
            provider: offer.0,
            name: offer.1.clone(),
        },
        from,
        to,
        points,
    };
    samples.extend(host.query(asked).await?.into_iter().map(sample_of));
    let floor = to.saturating_sub(range.blocks());
    samples.retain(|sample| sample.height >= floor);
    Ok(Series {
        offer,
        range,
        to,
        samples,
    })
}
