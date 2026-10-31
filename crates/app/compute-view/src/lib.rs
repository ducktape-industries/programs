//! Compute: each compute offer resources holds, its nodes' load split by the runs on them, and its
//! runs with each one's card (what it runs, from where it was asked), re-read whenever resources writes.
use resources::{
    AssignState, OfferId, OfferRule, OfferState, OfferView, Outcome, PageRequest, Reach, Resources,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use view::Task;
use view::methods::{BlobGet, ChainFacts, FactsAsk};
use view::pictures::blob_get_id;
use view::prelude::*;

pub mod history;
#[cfg(test)]
mod tests;
mod ui;

pub const KIND: &str = "compute";
pub const PAGE: u64 = 20;
pub const TABLE_PAGE: u64 = 25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    Running,
    Ended,
    All,
}

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
    selected: Option<(u64, String)>,
    filter: Filter,
    run: Option<(u64, u32)>,
    #[serde(default)]
    after: Vec<Vec<u8>>,
    #[serde(default)]
    paged: Option<(u64, String)>,
    opened: bool,
    #[serde(skip)]
    cards: HashMap<(u64, u32), Carded>,
    #[serde(skip)]
    reading: HashMap<(u64, u32), Task<()>>,
    #[serde(skip)]
    uses: HashMap<(u64, u32), Result<Option<Used>, String>>,
    #[serde(skip)]
    using: HashMap<(u64, u32), Task<()>>,
    #[serde(skip)]
    names: HashMap<u64, Option<String>>,
    #[serde(skip)]
    naming: HashMap<u64, Task<()>>,
    #[serde(skip)]
    unnamed: bool,
    #[serde(default)]
    range: history::Range,
    #[serde(default)]
    node: Option<String>,
    #[serde(skip)]
    picked: Option<u64>,
    #[serde(skip)]
    plots: HashMap<String, Bounds<Pixels>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Carded {
    Held(Box<Card>),
    Missing,
    Unread(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub pod: Option<String>,
    pub node: Option<String>,
    pub requester: Option<String>,
    pub notify: Notice,
    pub inputs: Vec<serde_json::Value>,
    pub containers: Vec<Container>,
    pub created: Option<String>,
    pub label: Option<String>,
    pub kept: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notice {
    pub channel: Option<String>,
    pub thread: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Container {
    pub name: Option<String>,
    pub image: Option<String>,
    pub command: Vec<String>,
    pub args: Vec<String>,
    pub workdir: Option<String>,
    pub env: Vec<String>,
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
            selected: None,
            filter: Filter::Running,
            run: None,
            after: Vec::new(),
            paged: None,
            opened: false,
            cards: HashMap::new(),
            reading: HashMap::new(),
            uses: HashMap::new(),
            using: HashMap::new(),
            names: HashMap::new(),
            naming: HashMap::new(),
            unnamed: false,
            range: history::Range::default(),
            node: None,
            picked: None,
            plots: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub kinds: Vec<Kind>,
    pub more: bool,
    #[serde(default)]
    pub history: Option<history::Series>,
    #[serde(default)]
    pub unread: Option<String>,
    #[serde(default)]
    pub times: Times,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Times {
    pub at: BTreeMap<u64, u64>,
    pub from: Option<u64>,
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
    pub direct: bool,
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
    pub running: u64,
    pub held: Vec<Run>,
    pub runs: Vec<Run>,
    pub next_runs: Option<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub cpu_used_m: u64,
    pub cpu_m: u64,
    pub memory_used: u64,
    pub memory: u64,
    pub disk_used: u64,
    pub disk: u64,
    pub network_received: Option<u64>,
    pub network_sent: Option<u64>,
}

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
            "disk_used" => |node, value| node.disk_used = value,
            "disk" => |node, value| node.disk = value,
            "network_received" => |node, value| node.network_received = Some(value),
            "network_sent" => |node, value| node.network_sent = Some(value),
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub request: u64,
    pub attempt: u32,
    pub state: String,
    pub by: u64,
    pub units: u64,
    pub since: u64,
    pub ended: Option<u64>,
    pub rule: String,
    pub class: String,
    pub group: String,
    pub node: Option<String>,
    pub load: Option<Load>,
    #[serde(default)]
    pub started_ms: Option<u64>,
    #[serde(default)]
    pub now_ms: Option<u64>,
    #[serde(skip)]
    pub used: Option<Used>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    pub wall_ms: Option<u64>,
    pub cpu_ms: Option<u64>,
    pub memory_peak: Option<u64>,
    pub disk_written: Option<u64>,
    pub cache_compiled: Option<u64>,
}

pub fn used_of(readings: &[(String, u64)]) -> Option<Used> {
    let read = |name: &str| {
        readings
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, value)| *value)
    };
    let used = Used {
        wall_ms: read("wall_ms"),
        cpu_ms: read("cpu_ms"),
        memory_peak: read("memory_peak"),
        disk_written: read("disk_written"),
        cache_compiled: read("cache_compiled"),
    };
    (used != Used::default()).then_some(used)
}

pub fn asker(run: &Run, carded: Option<&Carded>) -> u64 {
    let vouched = match carded {
        Some(Carded::Held(card)) => card.requester.as_deref().and_then(|said| said.parse().ok()),
        _ => None,
    };
    vouched.unwrap_or(run.by)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load {
    pub cpu_used_m: u64,
    pub memory_used: u64,
    pub disk_used: u64,
}

pub fn loads_of(readings: &[(String, u64)]) -> HashMap<(u64, u32), (Option<String>, Load)> {
    let mut loads: HashMap<(u64, u32), (Option<String>, Load)> = HashMap::new();
    for (key, value) in readings {
        let Some(rest) = key.strip_prefix("run.") else {
            continue;
        };
        let mut parts = rest.splitn(3, '.');
        let (Some(request), Some(attempt), Some(tail)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(request), Ok(attempt)) = (request.parse::<u64>(), attempt.parse::<u32>()) else {
            continue;
        };
        let entry = loads.entry((request, attempt)).or_default();
        match tail {
            "cpu_used_m" => entry.1.cpu_used_m = *value,
            "memory_used" => entry.1.memory_used = *value,
            "disk_used" => entry.1.disk_used = *value,
            _ => {
                if let Some(node) = tail.strip_prefix("node.") {
                    entry.0 = Some(node.to_owned());
                }
            }
        }
    }
    loads
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str = "Each compute offer still offered: its nodes' load split by the runs on them, and its runs with what each runs and who asked.";
    const ICON: &'static str = "icons/cpu.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Blob,
        Capability::Chain,
    ];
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
        let mut live: Vec<(u64, u32)> = self.run.into_iter().collect();
        if let Loadable::Ready(board) | Loadable::Reloading(board, _) = &*self.board {
            for offer in board.kinds.iter().flat_map(|kind| &kind.offers) {
                live.extend(offer.held.iter().map(|run| (run.request, run.attempt)));
            }
        }
        let cards = self.cards.len();
        self.cards
            .retain(|key, carded| matches!(carded, Carded::Held(_)) || !live.contains(key));
        self.uses.retain(|_, read| read.is_ok());
        if self.cards.len() < cards || std::mem::take(&mut self.unnamed) {
            cx.notify();
        }
        cx.reread(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.wanted()),
            Self::reread,
        );
    }

    fn set_range(&mut self, range: history::Range, cx: &mut Context<Self>) {
        self.range = range;
        self.picked = None;
        cx.notify();
        self.reread(cx);
    }

    fn set_node(&mut self, node: Option<String>, cx: &mut Context<Self>) {
        self.node = node;
        cx.notify();
    }

    fn pick(&mut self, picked: Option<u64>, cx: &mut Context<Self>) {
        if self.picked != picked {
            self.picked = picked;
            cx.notify();
        }
    }

    fn plotted(&mut self, plot: String, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.plots.get(&plot) != Some(&bounds) {
            self.plots.insert(plot, bounds);
            cx.notify();
        }
    }

    fn wanted(&self) -> Wanted {
        Wanted {
            shown: self.shown,
            table: self.selected.clone(),
            after: self.paged.clone().zip(self.after.last().cloned()),
            range: self.range,
            series: self.board.ready().and_then(|board| board.history.clone()),
            times: self
                .board
                .ready()
                .map(|board| board.times.clone())
                .unwrap_or_default(),
        }
    }

    fn page(&self, offer: &Offer) -> usize {
        match self.paged.as_ref() == Some(&(offer.provider, offer.name.clone())) {
            true => self.after.len(),
            false => 0,
        }
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE;
        cx.notify();
        self.reread(cx);
    }

    fn select(&mut self, offer: (u64, String), cx: &mut Context<Self>) {
        self.selected = Some(offer);
        self.opened = true;
        self.run = None;
        self.node = None;
        self.picked = None;
        self.after.clear();
        self.paged = None;
        cx.notify();
        self.reread(cx);
    }

    fn filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
        if !self.after.is_empty() {
            self.after.clear();
            self.reread(cx);
        }
    }

    fn card(&mut self, key: (u64, u32), cx: &mut Context<Self>) -> Option<Carded> {
        if let Some(carded) = self.cards.get(&key) {
            return Some(carded.clone());
        }
        if self.reading.contains_key(&key) {
            return None;
        }
        let host = cx.host();
        let task = cx.spawn(async move |this, cx| {
            let carded = read_card(host, key).await;
            let _ = this.update(cx, |view, cx| {
                view.reading.remove(&key);
                view.cards.insert(key, carded);
                cx.notify();
            });
        });
        self.reading.insert(key, task);
        None
    }

    fn with_used(&mut self, mut run: Run, cx: &mut Context<Self>) -> Run {
        let key = (run.request, run.attempt);
        if running(&run) {
            return run;
        }
        match self.uses.get(&key) {
            Some(Ok(used)) => run.used = *used,
            Some(Err(_)) => {}
            None if self.using.contains_key(&key) => {}
            None => {
                let host = cx.host();
                let task = cx.spawn(async move |this, cx| {
                    let asked = resources::ask::Usage {
                        request: key.0,
                        attempt: key.1,
                    };
                    let read = host.query(asked).await;
                    let read = read
                        .map(|usage| usage.and_then(|usage| used_of(&usage.provider)))
                        .map_err(|error| error.to_string());
                    let _ = this.update(cx, |view, cx| {
                        view.using.remove(&key);
                        view.uses.insert(key, read);
                        cx.notify();
                    });
                });
                self.using.insert(key, task);
            }
        }
        run
    }

    fn who(&mut self, account: u64, cx: &mut Context<Self>) -> String {
        let number = format!("account {account}");
        match self.names.get(&account) {
            Some(Some(name)) => return format!("{name} · {number}"),
            Some(None) => return number,
            None => {}
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = self.naming.entry(account) {
            let host = cx.host();
            slot.insert(cx.spawn(async move |this, cx| {
                let asked = identity::ask::Profile { number: account };
                let read = host.query(asked).await;
                let _ = this.update(cx, |view, cx| {
                    view.naming.remove(&account);
                    match read {
                        Ok(profile) => {
                            view.names
                                .insert(account, profile.map(|profile| profile.name));
                            cx.notify();
                        }
                        Err(_) => view.unnamed = true,
                    }
                });
            }));
        }
        number
    }

    fn close_offer(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        self.run = None;
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        match self.run {
            Some(_) => self.pick_run(None, cx),
            None => self.close_offer(cx),
        }
    }

    fn pick_run(&mut self, run: Option<(u64, u32)>, cx: &mut Context<Self>) {
        self.run = run;
        cx.notify();
    }

    fn next_page(&mut self, offer: (u64, String), after: Vec<u8>, cx: &mut Context<Self>) {
        if self.paged.as_ref() != Some(&offer) {
            self.after.clear();
            self.paged = Some(offer);
        }
        self.after.push(after);
        cx.notify();
        self.reread(cx);
    }

    fn previous_page(&mut self, cx: &mut Context<Self>) {
        self.after.pop();
        cx.notify();
        self.reread(cx);
    }
}

struct Wanted {
    shown: u64,
    table: Option<(u64, String)>,
    after: Option<((u64, String), Vec<u8>)>,
    range: history::Range,
    series: Option<history::Series>,
    times: Times,
}

async fn read_card(host: Host, (request, attempt): (u64, u32)) -> Carded {
    let asked = resources::ask::Card { request, attempt };
    let blob = match host.query(asked).await {
        Ok(Some(blob)) => blob,
        Ok(None) => return Carded::Missing,
        Err(error) => return Carded::Unread(error.message),
    };
    match host.ask::<BlobGet>(blob_get_id(&blob)).await {
        Ok(Some(body)) => match serde_json::from_slice::<Card>(&body) {
            Ok(card) => Carded::Held(Box::new(card)),
            Err(error) => Carded::Unread(error.to_string()),
        },
        Ok(None) => Carded::Unread("its card's blob is not held".to_owned()),
        Err(error) => Carded::Unread(error.message),
    }
}

fn first(limit: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, wanted: Wanted) -> Result<Board, Error> {
    let asked = resources::ask::Offers {
        kind: KIND.to_owned(),
        page: first(wanted.shown),
    };
    let offers = host.query(asked).await?;
    let mut board = Board {
        height: offers.height,
        more: offers.next.is_some(),
        ..Board::default()
    };
    let seen: Vec<OfferView> = offers
        .items
        .into_iter()
        .filter(|seen| !matches!(seen.offer.state, OfferState::Gone))
        .collect();
    let table = seen
        .iter()
        .position(|seen| chosen(seen, wanted.table.as_ref()))
        .unwrap_or(0);
    let mut shown = Kind {
        name: KIND.to_owned(),
        offers: Vec::new(),
    };
    for (at, seen) in seen.into_iter().enumerate() {
        let page = (at == table).then(|| {
            wanted
                .after
                .as_ref()
                .filter(|(offer, _)| chosen(&seen, Some(offer)))
                .map(|(_, after)| after.clone())
        });
        shown.offers.push(read_offer(&host, seen, page).await?);
    }
    let chosen = shown
        .offers
        .get(table)
        .map(|offer| (offer.provider, offer.name.clone()));
    if let Some(offer) = chosen {
        let tip = board.height;
        let shown_series = wanted.series;
        let due = shown_series
            .as_ref()
            .is_none_or(|series| series.due(&offer, wanted.range, tip));
        match due {
            false => board.history = shown_series,
            true => match history::read(&host, offer, wanted.range, tip, shown_series).await {
                Ok(series) => board.history = Some(series),
                Err(error) => board.unread = Some(error.message),
            },
        }
    }
    let heights = run_heights(&shown.offers, board.height);
    board.times = read_times(&host, wanted.times, heights).await;
    let now_ms = board.times.at.get(&board.height).copied();
    for offer in &mut shown.offers {
        for run in offer.held.iter_mut().chain(&mut offer.runs) {
            run.started_ms = board.times.at.get(&run.since).copied();
            run.now_ms = now_ms;
        }
    }
    if !shown.offers.is_empty() {
        board.kinds.push(shown);
    }
    Ok(board)
}

fn chosen(seen: &OfferView, table: Option<&(u64, String)>) -> bool {
    table.is_some_and(|(provider, name)| {
        seen.offer.provider == *provider && seen.offer.offer.name == *name
    })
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

fn rule_of(rule: OfferRule) -> &'static str {
    match rule {
        OfferRule::Only => "only",
        OfferRule::Preferred => "preferred",
        OfferRule::FreeLongest => "free longest",
        OfferRule::MostRoom => "most room",
        OfferRule::Took => "took",
    }
}

fn reached(reach: &Reach) -> String {
    match reach {
        Reach::Egress { service, .. } => service.clone(),
        Reach::Direct => "direct".to_owned(),
    }
}

fn run_of(assignment: resources::Assignment, by: u64, units: u64, ended: Option<u64>) -> Run {
    Run {
        request: assignment.request,
        attempt: assignment.attempt,
        state: run_state(assignment.state).to_owned(),
        by,
        units,
        since: assignment.height,
        ended,
        rule: rule_of(assignment.reason.rule).to_owned(),
        class: assignment.reason.class,
        group: assignment.reason.group,
        ..Run::default()
    }
}

fn loaded(mut run: Run, loads: &HashMap<(u64, u32), (Option<String>, Load)>) -> Run {
    if let Some((node, load)) = loads.get(&(run.request, run.attempt)) {
        run.node = node.clone();
        run.load = Some(*load);
    }
    run
}

async fn read_holds(
    host: &Host,
    offer: &OfferId,
    busy: u64,
) -> Result<Vec<resources::Assignment>, Error> {
    let mut held = Vec::new();
    let mut after = None;
    loop {
        let asked = resources::ask::Holds {
            offer: offer.clone(),
            page: PageRequest {
                after,
                limit: Some(busy.max(1)),
            },
        };
        let page = host.query(asked).await?;
        held.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(held),
        }
    }
}

async fn runs_of(
    host: &Host,
    holds: Vec<resources::Assignment>,
    page: &[Run],
) -> Result<Vec<Run>, Error> {
    let mut held = Vec::new();
    for assignment in holds {
        let key = (assignment.request, assignment.attempt);
        if let Some(run) = page.iter().find(|run| (run.request, run.attempt) == key) {
            held.push(run.clone());
            continue;
        }
        let asked = resources::ask::Request {
            id: assignment.request,
        };
        let request = host.query(asked).await?;
        let by = request.as_ref().map_or(0, |view| view.request.by);
        let units = request.map_or(0, |view| view.request.spec.needs.units);
        held.push(run_of(assignment, by, units, None));
    }
    Ok(held)
}

async fn read_offer(
    host: &Host,
    seen: OfferView,
    page: Option<Option<Vec<u8>>>,
) -> Result<Offer, Error> {
    let row = seen.offer;
    let id = OfferId {
        provider: row.provider,
        name: row.offer.name.clone(),
    };
    let record = host
        .query(resources::ask::Record { offer: id.clone() })
        .await?
        .unwrap_or_default();
    let holds = read_holds(host, &id, row.busy).await?;
    let running = holds.len() as u64;
    let (runs, held, next_runs) = match page {
        Some(after) => {
            let asked = resources::ask::Runs {
                offer: id,
                page: PageRequest {
                    after,
                    limit: Some(TABLE_PAGE),
                },
            };
            let ran = host.query(asked).await?;
            let runs: Vec<Run> = ran
                .items
                .into_iter()
                .map(|run| run_of(run.assignment, run.by, run.units, run.ended))
                .collect();
            let held = runs_of(host, holds, &runs).await?;
            (runs, held, ran.next)
        }
        None => (Vec::new(), Vec::new(), None),
    };
    let loads = seen
        .beat
        .as_ref()
        .map_or_else(HashMap::new, |beat| loads_of(&beat.readings));
    Ok(Offer {
        provider: row.provider,
        tag: resources::tag_of(row.provider, &row.offer.name),
        reach: reached(&row.offer.reach),
        direct: matches!(row.offer.reach, Reach::Direct),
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
        running,
        held: held.into_iter().map(|run| loaded(run, &loads)).collect(),
        runs: runs.into_iter().map(|run| loaded(run, &loads)).collect(),
        next_runs,
    })
}

pub fn running(run: &Run) -> bool {
    run.ended.is_none()
}

pub fn took(run: &Run, height: u64) -> u64 {
    run.ended.unwrap_or(height).saturating_sub(run.since)
}

fn run_heights(offers: &[Offer], tip: u64) -> BTreeSet<u64> {
    offers
        .iter()
        .flat_map(|offer| offer.held.iter().chain(&offer.runs))
        .flat_map(|run| [run.since, tip])
        .collect()
}

async fn read_times(host: &Host, kept: Times, heights: BTreeSet<u64>) -> Times {
    let listed = kept.from.unwrap_or(0);
    let mut times = Times {
        at: kept
            .at
            .into_iter()
            .filter(|(height, _)| heights.contains(height))
            .collect(),
        from: kept.from,
    };
    let unread: Vec<u64> = heights
        .iter()
        .copied()
        .filter(|height| *height >= listed && !times.at.contains_key(height))
        .collect();
    let (Some(&lowest), Some(&highest)) = (unread.first(), unread.last()) else {
        return times;
    };
    let asked = FactsAsk {
        before: Some(highest + 1),
        limit: u32::try_from(highest - lowest + 1).unwrap_or(u32::MAX),
    };
    let Ok(page) = host.ask::<ChainFacts>(asked).await else {
        return times;
    };
    times.from = page.listed_from.or(times.from);
    for block in page.blocks {
        if heights.contains(&block.height) {
            times.at.insert(block.height, block.time);
        }
    }
    times
}

pub fn age_ms(run: &Run, created_ms: Option<u64>) -> Option<u64> {
    let started = run.started_ms.or(created_ms)?;
    Some(run.now_ms?.saturating_sub(started))
}

pub fn created_ms(created: &str) -> Option<u64> {
    let (date, time) = created.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<i64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let time = time.split('.').next()?;
    let mut time = time.splitn(3, ':').map(str::parse::<i64>);
    let (hour, minute, second) = (time.next()?.ok()?, time.next()?.ok()?, time.next()?.ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    u64::try_from(seconds.checked_mul(1000)?).ok()
}

pub fn elapsed(ms: u64) -> String {
    let seconds = ms / 1000;
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{minutes}m {}s", seconds % 60),
        3600..86_400 => format!("{}h {minutes}m", seconds / 3600),
        _ => format!("{days}d {hours}h"),
    }
}

export_view!(Compute);
