//! Releases: what went live on the network a day at a time, each told in its #release post, with
//! the tokens the job that shipped it spent; re-read when programs takes a change in or the
//! release room gets a post.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use view::Task;
use view::methods::{ChainFacts, ChainStatus, FactsAsk, HostSession};
use view::prelude::*;

pub mod model;
#[cfg(test)]
mod tests;
mod ui;

pub use model::{Kind, Post, Release, Step, Took};

pub const RELEASE_ROOM: &str = "release";
pub const APP_REPO: &str = "app";
pub const CORE_REPO: &str = "core";
pub const COMMAND_LINE_WORKFLOW: &str = "release-ducktape.toml";
pub const TAGS: &str = "refs/tags/release/";
const PAGE: u64 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    Week,
    #[default]
    Month,
    Quarter,
}

impl Range {
    pub const ALL: [Range; 3] = [Range::Week, Range::Month, Range::Quarter];

    pub fn days(self) -> u64 {
        match self {
            Range::Week => 7,
            Range::Month => 30,
            Range::Quarter => 90,
        }
    }

    pub fn label(self) -> String {
        format!("{} days", self.days())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub now: u64,
    pub first_day: u64,
    pub head_seq: u64,
    pub releases: Vec<Release>,
    pub took: BTreeMap<String, Took>,
}

impl Board {
    pub fn today(&self) -> u64 {
        model::day_of(self.now)
    }

    pub fn days(&self) -> Vec<model::Day> {
        model::days(&self.releases, &self.took, self.first_day, self.today())
    }

    pub fn took(&self, release: &Release) -> Option<&Took> {
        release.job.as_ref().and_then(|job| self.took.get(job))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Releases {
    board: Reread<Board>,
    range: Range,
    day: Option<u64>,
    kind: Option<Kind>,
    picked: Option<String>,
    opened: bool,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    names: BTreeMap<u64, Option<String>>,
    #[serde(skip)]
    naming: BTreeMap<u64, Task<()>>,
    #[serde(skip)]
    heads: Option<Task<()>>,
    #[serde(skip)]
    hovered: Option<u64>,
    #[serde(skip)]
    plots: BTreeMap<String, Bounds<Pixels>>,
}

impl View for Releases {
    const NAME: &'static str = "Releases";
    const GROUP: &'static str = "Monitor";
    const DESCRIPTION: &'static str = "What went live on the network each day: program changes, app and command line releases, each told in its release post, with the tokens the job that shipped it spent.";
    const ICON: &'static str = "icons/rocket.svg";
    const TINT: Tint = Tint::Green;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Chain,
        Capability::Link,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                if view.chain != session.chain_id {
                    view.chain = session.chain_id;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<Changes<programs::Programs>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("programs' changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<conversations::Conversations>>((), |view, change, cx| match change {
            Ok(Some(change)) => {
                if change.touches::<conversations::Conversations, _>(&newest()) {
                    view.posted(cx);
                }
            }
            Ok(None) => view.reread(cx),
            Err(refusal) => cx.log_refused("conversations' changes", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

impl Releases {
    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.range),
            Self::reread,
        );
    }

    fn posted(&mut self, cx: &mut Context<Self>) {
        if self.heads.is_some() {
            return;
        }
        let host = cx.host();
        self.heads = Some(cx.spawn(async move |this, cx| {
            let head = host
                .query(newest())
                .await
                .ok()
                .and_then(|roots| roots.items.first().map(|row| row.seq));
            let _ = this.update(cx, |view, cx| {
                view.heads = None;
                let known = view.board.ready().map(|board| board.head_seq);
                if head.is_some() && head != known {
                    view.reread(cx);
                }
            });
        }));
    }

    fn set_range(&mut self, range: Range, cx: &mut Context<Self>) {
        if self.range != range {
            self.range = range;
            self.day = None;
            cx.notify();
            self.reread(cx);
        }
    }

    fn pick_day(&mut self, day: u64, cx: &mut Context<Self>) {
        self.day = Some(day);
        self.picked = None;
        self.hovered = None;
        cx.notify();
    }

    fn pick_kind(&mut self, kind: Option<Kind>, cx: &mut Context<Self>) {
        self.kind = kind;
        cx.notify();
    }

    fn pick(&mut self, key: String, cx: &mut Context<Self>) {
        self.picked = Some(key);
        self.opened = true;
        cx.notify();
    }

    fn hover(&mut self, time: Option<u64>, cx: &mut Context<Self>) {
        if self.hovered != time {
            self.hovered = time;
            cx.notify();
        }
    }

    fn pressed(&mut self, time: Option<u64>, cx: &mut Context<Self>) {
        if let Some(time) = time {
            self.pick_day(model::day_of(time), cx);
        }
    }

    fn plotted(&mut self, plot: String, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.plots.get(&plot) != Some(&bounds) {
            self.plots.insert(plot, bounds);
            cx.notify();
        }
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        cx.notify();
    }

    fn day(&self, board: &Board) -> u64 {
        self.day.unwrap_or_else(|| board.today())
    }

    fn shown<'a>(&self, board: &'a Board) -> Vec<&'a Release> {
        let day = self.day(board);
        board
            .releases
            .iter()
            .filter(|release| model::day_of(release.time) == day)
            .filter(|release| self.kind.is_none_or(|kind| release.kind == kind))
            .collect()
    }

    fn chosen<'a>(&self, board: &'a Board) -> Option<&'a Release> {
        let shown = self.shown(board);
        let picked = self
            .picked
            .as_ref()
            .and_then(|key| shown.iter().find(|release| &release.key == key).copied());
        picked.or_else(|| shown.first().copied())
    }

    fn post_link(&self, post: &Post) -> Option<String> {
        let seq = post.seq.to_string();
        ducklink::mint(&self.chain, chat::PROGRAM, &[RELEASE_ROOM, &seq])
    }

    fn who(&mut self, account: u64, cx: &mut Context<Self>) -> String {
        let number = format!("account {account}");
        match self.names.get(&account) {
            Some(Some(name)) => return name.clone(),
            Some(None) => return number,
            None => {}
        }
        if let std::collections::btree_map::Entry::Vacant(slot) = self.naming.entry(account) {
            let host = cx.host();
            slot.insert(cx.spawn(async move |this, cx| {
                let read = host.query(identity::ask::Profile { number: account }).await;
                let _ = this.update(cx, |view, cx| {
                    view.naming.remove(&account);
                    let name = read.ok().flatten().map(|profile| profile.name);
                    view.names.insert(account, name);
                    cx.notify();
                });
            }));
        }
        number
    }
}

fn newest() -> conversations::ask::Roots {
    conversations::ask::Roots {
        at: conversations::Address::of(chat::room(RELEASE_ROOM)),
        viewer: Vec::new(),
        page: page(None, 1),
    }
}

fn page(after: Option<Vec<u8>>, limit: u64) -> programs::PageRequest {
    programs::PageRequest {
        after,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, range: Range) -> Result<Board, Error> {
    let status = host.ask::<ChainStatus>(()).await?;
    let tip = FactsAsk {
        before: Some(status.height + 1),
        limit: 1,
    };
    let facts = host.ask::<ChainFacts>(tip).await?;
    let Some(tip) = facts.blocks.first() else {
        return Err(view::host::malformed(format!(
            "the node keeps no block at or below {}",
            status.height
        )));
    };
    let now = model::millis(tip.time);
    let first_day = model::day_of(now).saturating_sub(range.days() - 1);
    let local_midnight = first_day * model::DAY_MS;
    let from = now.saturating_sub(view::design::local(now).saturating_sub(local_midnight));
    let mut releases = landed(&host, from).await?;
    releases.extend(tagged(&host, from).await?);
    releases.extend(commandline(&host, from).await?);
    model::mark_rollbacks(&mut releases);
    releases.sort_by(|a, b| b.time.cmp(&a.time).then(a.key.cmp(&b.key)));
    let (posts, head_seq) = posts(&host, from).await?;
    model::match_posts(&mut releases, &posts);
    jobs(&host, &mut releases).await?;
    let took = took(&host, &releases).await?;
    Ok(Board {
        height: status.height,
        now,
        first_day,
        head_seq,
        releases,
        took,
    })
}

async fn landed(host: &Host, from: u64) -> Result<Vec<Release>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let asked = programs::ask::Landed {
            page: page(after, PAGE),
        };
        let landed = host.query(asked).await?;
        let mut older = false;
        for row in &landed.items {
            let release = model::landed(row);
            older = release.time < from;
            if older {
                break;
            }
            found.push(release);
        }
        match (older, landed.next) {
            (false, Some(next)) => after = Some(next),
            _ => return Ok(found),
        }
    }
}

async fn forge_ask(host: &Host, query: forge::Query) -> Result<forge::Reply, Error> {
    host.ask::<Query<forge::Forge>>(query).await
}

async fn tagged(host: &Host, from: u64) -> Result<Vec<Release>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let asked = forge::Query::RefNames {
            repo: APP_REPO.into(),
            prefix: TAGS.into(),
            page: page(after, PAGE),
        };
        let forge::Reply::RefNames { page: names, .. } = forge_ask(host, asked).await? else {
            return Err(view::host::malformed(
                "forge answered RefNames with another reply".into(),
            ));
        };
        let releases = names
            .items
            .iter()
            .filter_map(|name| model::tagged(&name.name, &name.target));
        found.extend(releases.filter(|release| release.time >= from));
        match names.next {
            Some(next) => after = Some(next),
            None => return Ok(found),
        }
    }
}

async fn commandline(host: &Host, from: u64) -> Result<Vec<Release>, Error> {
    let mut runs = Vec::new();
    let mut after = None;
    loop {
        let asked = forge::Query::Runs {
            repo: CORE_REPO.into(),
            event: forge::CiEvent::Manual,
            page: page(after, PAGE),
        };
        let forge::Reply::Runs { page, .. } = forge_ask(host, asked).await? else {
            return Err(view::host::malformed(
                "forge answered Runs with another reply".into(),
            ));
        };
        runs.extend(
            page.items
                .into_iter()
                .filter(|run| run.workflow == COMMAND_LINE_WORKFLOW),
        );
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for run in runs.into_iter().rev() {
        if !seen.insert(run.commit.clone()) {
            continue;
        }
        let asked = forge::Query::Statuses {
            repo: CORE_REPO.into(),
            commit: run.commit.clone(),
            page: page(None, PAGE),
        };
        let forge::Reply::Statuses { page: statuses, .. } = forge_ask(host, asked).await? else {
            return Err(view::host::malformed(
                "forge answered Statuses with another reply".into(),
            ));
        };
        let mirrored = statuses.items.iter().find(|status| {
            let mirror = status.context.ends_with("#mirror");
            mirror && status.state == forge::CheckState::Passed
        });
        let Some(mirrored) = mirrored else {
            continue;
        };
        let asked = FactsAsk {
            before: Some(mirrored.height + 1),
            limit: 1,
        };
        let facts = host.ask::<ChainFacts>(asked).await?;
        let Some(block) = facts.blocks.first() else {
            continue;
        };
        let release = model::commandline(&run.commit, run.id, mirrored.height, block.time);
        if release.time >= from {
            found.push(release);
        }
    }
    Ok(found)
}

async fn posts(host: &Host, from: u64) -> Result<(Vec<Post>, u64), Error> {
    let asked = chat::ask::Channel {
        channel_id: RELEASE_ROOM.into(),
    };
    if host.query(asked).await?.is_none() {
        return Ok((Vec::new(), 0));
    }
    let mut found = Vec::new();
    let mut after = None;
    let mut head = 0;
    loop {
        let first = after.is_none();
        let asked = conversations::ask::Roots {
            at: conversations::Address::of(chat::room(RELEASE_ROOM)),
            viewer: Vec::new(),
            page: page(after, PAGE),
        };
        let roots = host.query(asked).await?;
        if first {
            head = roots.items.first().map_or(0, |row| row.seq);
        }
        let mut older = false;
        for row in roots.items.iter().filter(|row| !row.deleted) {
            older = model::millis(row.time) + model::DAY_MS < from;
            if older {
                break;
            }
            found.push(model::post(row.seq, &row.message_id, row.time, &row.text));
        }
        match (older, roots.next) {
            (false, Some(next)) => after = Some(next),
            _ => return Ok((found, head)),
        }
    }
}

async fn jobs(host: &Host, releases: &mut [Release]) -> Result<(), Error> {
    let messages: BTreeSet<String> = releases
        .iter()
        .filter_map(|release| release.post.as_ref())
        .map(|post| post.message_id.clone())
        .collect();
    let messages: Vec<String> = messages.into_iter().collect();
    let mut conversations: BTreeMap<String, u64> = BTreeMap::new();
    let mut after = None;
    while !messages.is_empty() {
        let asked = harness::ask::PostFacts {
            messages: messages.clone(),
            page: page(after, PAGE),
        };
        let facts = host.query(asked).await?;
        for fact in facts.items {
            conversations.insert(fact.message, fact.conversation);
        }
        match facts.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let asked: BTreeSet<u64> = conversations.values().copied().collect();
    let asked: Vec<u64> = asked.into_iter().collect();
    let mut channels: BTreeMap<u64, String> = BTreeMap::new();
    let mut after = None;
    while !asked.is_empty() {
        let places = harness::ask::ThreadPlaces {
            conversations: asked.clone(),
            page: page(after, PAGE),
        };
        let places = host.query(places).await?;
        for place in places.items {
            if let Some(channel) = place.channel {
                channels.insert(place.conversation, channel);
            }
        }
        match places.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    for release in releases.iter_mut() {
        let job = release
            .post
            .as_ref()
            .and_then(|post| conversations.get(&post.message_id))
            .and_then(|conversation| channels.get(conversation))
            .filter(|channel| channel.starts_with("j-"));
        release.job = job.cloned();
    }
    Ok(())
}

async fn took(host: &Host, releases: &[Release]) -> Result<BTreeMap<String, Took>, Error> {
    let jobs: BTreeSet<String> = releases.iter().filter_map(|r| r.job.clone()).collect();
    let mut took = BTreeMap::new();
    if jobs.is_empty() {
        return Ok(took);
    }
    let mut rooms: BTreeMap<String, String> =
        jobs.iter().map(|job| (job.clone(), job.clone())).collect();
    let job_rooms: Vec<String> = jobs.iter().cloned().collect();
    let mut after = None;
    loop {
        let asked = forge_chat::ask::RoomChanges {
            rooms: job_rooms.clone(),
            page: page(after, PAGE * 5),
        };
        let changes = host.query(asked).await?;
        for mirror in changes.items {
            rooms.insert(format!("forge:{}:{}", mirror.repo, mirror.n), mirror.room);
        }
        match changes.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let channels: Vec<String> = rooms.keys().cloned().collect();
    let mut counted = BTreeSet::new();
    let mut after = None;
    loop {
        let asked = harness::ask::ChannelTallies {
            channels: channels.clone(),
            page: page(after, PAGE),
        };
        let tallies = host.query(asked).await?;
        for row in tallies.items {
            let (Some(job), Some(tally)) = (rooms.get(&row.channel), row.tally) else {
                continue;
            };
            if !counted.insert((job.clone(), row.conversation)) {
                continue;
            }
            took.entry(job.clone())
                .or_insert_with(Took::default)
                .add(row.agent, &tally.usage);
        }
        match tallies.next {
            Some(next) => after = Some(next),
            None => return Ok(took),
        }
    }
}

#[cfg(feature = "export")]
export_view!(Releases);
