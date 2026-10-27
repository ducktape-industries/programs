//! Compute: each offer resources holds, kind by kind, with its slots, beat and lifetime counts, and
//! its latest runs (who asked, when they started and ended), re-read whenever resources writes.
use resources::{
    AssignState, OfferId, OfferState, OfferView, Outcome, PageRequest, Reach, Resources,
};
use serde::{Deserialize, Serialize};
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const KIND: &str = "compute";
pub const PAGE: u64 = 20;
pub const RUNS_PAGE: u64 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    Running,
    Failed,
    #[default]
    All,
}

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
    runs_shown: u64,
    selected: Option<(u64, String)>,
    filter: Filter,
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
            runs_shown: RUNS_PAGE,
            selected: None,
            filter: Filter::All,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub kinds: Vec<Kind>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kind {
    pub name: String,
    pub offers: Vec<Offer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub provider: u64,
    pub name: String,
    pub tag: String,
    pub reach: String,
    pub slots: u64,
    pub busy: u64,
    pub state: String,
    pub beat: Option<u64>,
    pub free: Option<u64>,
    pub nodes: Vec<Node>,
    pub admitted: bool,
    pub assigned: u64,
    pub ended: u64,
    pub unrun: u64,
    pub runs: Vec<Run>,
    pub more_runs: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub cpu_used_m: u64,
    pub cpu_m: u64,
    pub memory_used: u64,
    pub memory: u64,
}

// a beat's per-node load readings, each `node.<name>.<measure>`
pub fn nodes_of(readings: &[(String, u64)]) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    for (key, value) in readings {
        let Some((name, measure)) = key
            .strip_prefix("node.")
            .and_then(|key| key.rsplit_once('.'))
        else {
            continue;
        };
        let set: fn(&mut Node, u64) = match measure {
            "cpu_used_m" => |node, value| node.cpu_used_m = value,
            "cpu_m" => |node, value| node.cpu_m = value,
            "memory_used" => |node, value| node.memory_used = value,
            "memory" => |node, value| node.memory = value,
            _ => continue,
        };
        let at = match nodes.iter().position(|node| node.name == name) {
            Some(at) => at,
            None => {
                nodes.push(Node {
                    name: name.to_owned(),
                    ..Node::default()
                });
                nodes.len() - 1
            }
        };
        set(&mut nodes[at], *value);
    }
    nodes.sort_by(|one, other| one.name.cmp(&other.name));
    nodes
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub request: u64,
    pub attempt: u32,
    pub state: String,
    pub by: u64,
    pub units: u64,
    pub since: u64,
    pub ended: Option<u64>,
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str = "Each compute offer still offered: its slots, beat and counts, how busy it has been, and its runs.";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<Resources>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("resources' changes", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Compute {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.shown, view.runs_shown),
            Self::reread,
        );
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE;
        self.runs_shown += RUNS_PAGE;
        cx.notify();
        self.reread(cx);
    }

    fn select(&mut self, offer: (u64, String), cx: &mut Context<Self>) {
        self.selected = Some(offer);
        cx.notify();
    }

    fn filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
    }
}

fn first(limit: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, limit: u64, runs: u64) -> Result<Board, Error> {
    let asked = resources::ask::Offers {
        kind: KIND.to_owned(),
        page: first(limit),
    };
    let offers = host.query(asked).await?;
    let mut board = Board {
        height: offers.height,
        more: offers.next.is_some(),
        ..Board::default()
    };
    let mut shown = Kind {
        name: KIND.to_owned(),
        offers: Vec::new(),
    };
    for seen in offers.items {
        if matches!(seen.offer.state, OfferState::Gone) {
            continue;
        }
        shown.offers.push(read_offer(&host, seen, runs).await?);
    }
    if !shown.offers.is_empty() {
        board.kinds.push(shown);
    }
    Ok(board)
}

fn offer_state(state: OfferState) -> &'static str {
    match state {
        OfferState::Ready => "ready",
        OfferState::Missed => "missed",
        OfferState::Lapsed => "lapsed",
        OfferState::Draining => "draining",
        OfferState::Gone => "gone",
    }
}

fn run_state(state: AssignState) -> &'static str {
    match state {
        AssignState::Assigned => "assigned",
        AssignState::Claimed => "claimed",
        AssignState::Stopping => "stopping",
        AssignState::Ended(Outcome::Passed) => "passed",
        AssignState::Ended(Outcome::Failed) => "failed",
        AssignState::Ended(Outcome::Errored) => "errored",
        AssignState::Ended(Outcome::Cancelled) => "cancelled",
        AssignState::Declined => "declined",
        AssignState::Missed => "missed",
        AssignState::Lost => "lost",
    }
}

fn reached(reach: &Reach) -> String {
    match reach {
        Reach::Egress { service, .. } => service.clone(),
        Reach::Direct => "direct".to_owned(),
    }
}

async fn read_offer(host: &Host, seen: OfferView, limit: u64) -> Result<Offer, Error> {
    let row = seen.offer;
    let id = OfferId {
        provider: row.provider,
        name: row.offer.name.clone(),
    };
    let record = host
        .query(resources::ask::Record { offer: id.clone() })
        .await?
        .unwrap_or_default();
    let asked = resources::ask::Runs {
        offer: id,
        page: first(limit),
    };
    let ran = host.query(asked).await?;
    let runs = ran
        .items
        .into_iter()
        .map(|run| Run {
            request: run.assignment.request,
            attempt: run.assignment.attempt,
            state: run_state(run.assignment.state).to_owned(),
            by: run.by,
            units: run.units,
            since: run.assignment.height,
            ended: run.ended,
        })
        .collect();
    Ok(Offer {
        provider: row.provider,
        tag: resources::tag_of(row.provider, &row.offer.name),
        reach: reached(&row.offer.reach),
        name: row.offer.name,
        slots: row.offer.capacity,
        busy: row.busy,
        state: offer_state(row.state).to_owned(),
        beat: seen.beat.as_ref().map(|beat| beat.height),
        nodes: seen
            .beat
            .as_ref()
            .map_or_else(Vec::new, |beat| nodes_of(&beat.readings)),
        free: seen.beat.map(|beat| beat.free),
        admitted: seen.admitted,
        assigned: record.assigned,
        ended: record.ended,
        unrun: record.declined + record.missed + record.lost,
        runs,
        more_runs: ran.next.is_some(),
    })
}

pub const SPARK_BUCKETS: usize = 24;

pub fn running(run: &Run) -> bool {
    run.ended.is_none()
}

pub fn failed(run: &Run) -> bool {
    matches!(
        run.state.as_str(),
        "failed" | "errored" | "declined" | "missed" | "lost"
    )
}

pub fn took(run: &Run, height: u64) -> u64 {
    run.ended.unwrap_or(height).saturating_sub(run.since)
}

pub fn busy_at<'a>(runs: impl IntoIterator<Item = &'a Run>, at: u64) -> u128 {
    let holding = |run: &&Run| run.since <= at && run.ended.is_none_or(|ended| ended > at);
    let held = runs.into_iter().filter(holding);
    held.map(|run| u128::from(run.units)).sum()
}

pub fn since(board: &Board) -> u64 {
    let starts = board.kinds.iter().flat_map(|kind| &kind.offers);
    let starts = starts.flat_map(|offer| &offer.runs).map(|run| run.since);
    starts.min().unwrap_or(board.height)
}

pub fn stretch(runs: &[Run], height: u64) -> u64 {
    let mut spans: Vec<(u64, u64)> = runs
        .iter()
        .map(|run| (run.since, run.ended.unwrap_or(height)))
        .collect();
    spans.sort_unstable();
    let mut from = height;
    let mut reach = 0;
    for (since, until) in spans {
        if since > reach {
            from = since;
        }
        reach = reach.max(until);
    }
    from
}

pub fn series(runs: &[Run], from: u64, to: u64) -> Vec<u128> {
    let span = to.saturating_sub(from).max(1);
    (0..SPARK_BUCKETS)
        .map(|bucket| {
            let at = from + span * bucket as u64 / (SPARK_BUCKETS as u64 - 1);
            busy_at(runs, at)
        })
        .collect()
}

pub struct Lane<'a> {
    pub slots: u64,
    pub runs: Vec<&'a Run>,
}

pub fn lanes(runs: &[Run], height: u64) -> Vec<Lane<'_>> {
    let mut ordered: Vec<&Run> = runs.iter().collect();
    ordered.sort_by_key(|run| (run.since, run.request));
    let mut lanes: Vec<Lane> = Vec::new();
    for run in ordered {
        let mut wanted = run.units.max(1);
        let mut index = 0;
        while wanted > 0 && index < lanes.len() {
            let lane = &mut lanes[index];
            let last = lane
                .runs
                .last()
                .map_or(0, |last| last.ended.unwrap_or(height + 1));
            let free = last <= run.since;
            if free && lane.slots > wanted {
                let rest = Lane {
                    slots: lane.slots - wanted,
                    runs: lane.runs.clone(),
                };
                lane.slots = wanted;
                lane.runs.push(run);
                wanted = 0;
                lanes.insert(index + 1, rest);
            } else if free {
                wanted -= lane.slots;
                lane.runs.push(run);
            }
            index += 1;
        }
        if wanted > 0 {
            lanes.push(Lane {
                slots: wanted,
                runs: vec![run],
            });
        }
    }
    lanes
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub busy: u128,
    pub slots: u128,
    pub peak: u128,
    pub runs: u64,
    pub running: u64,
    pub failed: u64,
    pub median: Option<u64>,
}

pub fn totals(board: &Board) -> Totals {
    let offers: Vec<&Offer> = board.kinds.iter().flat_map(|kind| &kind.offers).collect();
    let runs: Vec<&Run> = offers.iter().flat_map(|offer| &offer.runs).collect();
    let peak = runs
        .iter()
        .map(|run| busy_at(runs.iter().copied(), run.since))
        .max()
        .unwrap_or(0);
    let mut took_each: Vec<u64> = runs
        .iter()
        .filter(|run| !running(run))
        .map(|run| took(run, board.height))
        .collect();
    took_each.sort_unstable();
    Totals {
        busy: offers.iter().map(|offer| u128::from(offer.busy)).sum(),
        slots: offers.iter().map(|offer| u128::from(offer.slots)).sum(),
        peak,
        runs: runs.len() as u64,
        running: runs.iter().filter(|run| running(run)).count() as u64,
        failed: runs.iter().filter(|run| failed(run)).count() as u64,
        median: took_each.get(took_each.len() / 2).copied(),
    }
}

export_view!(Compute);
