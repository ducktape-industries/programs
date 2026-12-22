//! Every read the screens make: the roster (harness's cards, the accounts, the rooms
//! its conversations sit in), one agent in full (who writes, topics, tallies, bound
//! conversations), one transcript as far as its list shows it, the models and services.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;
use std::rc::Rc;

use access_contract::Writers;
use harness_contract::{
    AgentSetup, Asking, Awaited, BlobId, Body, ConversationModel, FinalError, Frame, PageResponse,
    Partial, ProviderModel, SessionRow, SessionStatus, SessionsOf, Spoken, Tally, ThreadRow,
    ToolInfo, Usage, WaitRow, WaitsNotOver, WithheldFrame,
};
use identity_contract::{Ownership, PageRequest};
use policy_view::link;
use view::prelude::*;

use crate::stats::{Failing, Standing, put_failing};

pub(crate) fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

#[derive(PartialEq)]
pub(crate) struct Roster {
    pub agents: Vec<Card>,
    pub names: HashMap<u64, String>,
    // each account's picture by its number, as its card holds it
    pub avatars: HashMap<u64, BlobId>,
    // the rooms the session has named, by channel id, which a thread's place holds
    pub rooms: Rooms,
    // the newest head's time, in milliseconds: now, as the chain tells it
    pub now: u64,
    pub files: HashMap<u64, ConfigFile>,
}

/// What files answers of a configuration file's path: the file there, if one is, or its refusal of
/// the path. Either is that one agent's own.
pub(crate) type ConfigFile = Result<Option<BlobId>, Error>;

// One account whose script calls harness, as the list draws it: harness's card of it
// (`AgentCard`), with its name and its note from identity.
#[derive(PartialEq)]
pub(crate) struct Card {
    pub name: String,
    pub setup: AgentSetup,
    pub open: u64,
    pub closed: u64,
    // when one of its conversations last moved, once it has one
    pub last_time: Option<u64>,
    pub newest: Option<Spoken>,
    // each open conversation asking, newest first
    pub asking: Vec<Spoken>,
    pub failing: Vec<Failing>,
    pub serving: Option<usize>,
    pub waits: WaitsNotOver,
    // "suspended" or "revoked", for an agent that is
    pub note: Option<&'static str>,
}

impl Roster {
    pub fn name(&self, number: u64) -> String {
        self.names
            .get(&number)
            .cloned()
            .unwrap_or_else(|| format!("account {number}"))
    }

    pub fn card(&self, agent: u64) -> Option<&Card> {
        self.agents.iter().find(|card| card.setup.agent == agent)
    }
}

pub(crate) async fn setup(host: &Host, agent: u64) -> Result<Option<AgentSetup>, Error> {
    host.query(harness_contract::ask::Agent { agent }).await
}

// what a list or a conversation shows of an agent: its setup without its system prompt, which
// only the agent's own screen reads (`setup`)
async fn card(host: &Host, thread: u64) -> Result<Option<AgentSetup>, Error> {
    host.query(harness_contract::ask::ThreadCard { thread })
        .await
}

// Each chat room's name the session has read, by channel id: a read names the rooms it meets that
// the session has not named (`name_rooms`), and a rename waits for the next session.
pub(crate) type Rooms = Rc<RefCell<HashMap<String, String>>>;

// the channel of a place in chat
fn room_of(place: &str) -> Option<&str> {
    place.strip_prefix("chat/")
}

// each room of `channels` the session has not named yet, named in one read; a DM reads as the
// person it is with, so it needs no name
pub(crate) async fn name_rooms(
    host: &Host,
    rooms: &Rooms,
    channels: Vec<&str>,
) -> Result<(), Error> {
    let ids: BTreeSet<String> = {
        let named = rooms.borrow();
        let unnamed = channels
            .into_iter()
            .filter(|id| !chat_contract::is_direct(id) && !named.contains_key(*id));
        unnamed.map(str::to_owned).collect()
    };
    if ids.is_empty() {
        return Ok(());
    }
    let asked = chat_contract::ask::Names {
        ids: ids.into_iter().collect(),
    };
    let names = host.query(asked).await?;
    rooms.borrow_mut().extend(names);
    Ok(())
}

// every room's name, for the setup's room finder, which searches them all
pub(crate) async fn every_room(host: Host, rooms: Rooms) -> Result<(), Error> {
    let every = host
        .query_all(|after| chat_contract::ask::Channels { page: page(after) })
        .await?;
    let named = every
        .into_iter()
        .map(|info| (info.channel.id, info.channel.name));
    rooms.borrow_mut().extend(named);
    Ok(())
}

pub(crate) async fn roster(host: Host, rooms: Rooms, now: Rc<Cell<u64>>) -> Result<Roster, Error> {
    let accounts = host
        .query_all(|after| identity_contract::ask::List { page: page(after) })
        .await?;
    let cards = host
        .query_all(|after| harness_contract::ask::Cards { page: page(after) })
        .await?;
    let failing = crate::stats::failing_now(&host, &rooms).await?;
    let waits = cards.iter().map(|card| not_over(&host, card.setup.agent));
    let waits = futures::future::try_join_all(waits).await?;
    let spoken = cards
        .iter()
        .flat_map(|card| card.newest.iter().chain(&card.asking));
    let channels = spoken.filter_map(|said| room_of(&said.thread.place));
    name_rooms(&host, &rooms, channels.collect()).await?;
    let agents = cards
        .into_iter()
        .zip(waits)
        .map(|(card, waits)| {
            let number = card.setup.agent;
            let account = accounts.iter().find(|account| account.number == number);
            let failing = (failing.iter())
                .filter(|failing| failing.agent == number)
                .cloned()
                .collect();
            let name = account.map_or_else(
                || format!("account {number}"),
                |account| account.card.name.clone(),
            );
            drawn(card, name, account.and_then(note), failing, waits)
        })
        .collect();
    Ok(Roster {
        agents,
        avatars: accounts
            .iter()
            .filter_map(|account| Some((account.number, account.card.avatar?)))
            .collect(),
        names: accounts
            .into_iter()
            .map(|account| (account.number, account.card.name))
            .collect(),
        rooms,
        now: now.get(),
        files: HashMap::new(),
    })
}

fn note(account: &identity_contract::Account) -> Option<&'static str> {
    view::design::note(&account.kind())
}

fn drawn(
    card: harness_contract::AgentCard,
    name: String,
    note: Option<&'static str>,
    failing: Vec<Failing>,
    waits: WaitsNotOver,
) -> Card {
    Card {
        name,
        note,
        open: card.open,
        closed: card.closed,
        last_time: (card.open + card.closed > 0).then_some(card.last_time),
        newest: card.newest,
        asking: card.asking,
        failing,
        serving: card.serving.map(|serving| serving as usize),
        waits,
        setup: card.setup,
    }
}

impl Card {
    // the conversation read alone, in its place among those asking
    fn spoke(&mut self, row: &SessionRow) -> bool {
        let thread = &row.session.row;
        let said = Spoken {
            thread: thread.clone(),
            topic: row.session.topic.clone(),
        };
        let before = (self.asking.clone(), self.newest.clone(), self.last_time);
        self.asking.retain(|held| held.thread.id != thread.id);
        let asks = !thread.closed && thread.asking != Asking::Idle;
        if asks {
            let at = (self.asking).partition_point(|held| held.thread.id > thread.id);
            self.asking.insert(at, said.clone());
        }
        let newest = (self.newest.as_ref()).is_none_or(|held| held.thread.id <= thread.id);
        if newest {
            self.newest = Some(said);
        }
        self.last_time = self.last_time.max(Some(thread.last_time));
        before != (self.asking.clone(), self.newest.clone(), self.last_time)
    }
}

/// What blocks wrote that the roster draws, gathered until it is read: the agents whose card is
/// read again, the conversations read alone, those whose waits moved, the accounts written, and
/// whether files, model's pool or a window moved under the cards.
#[derive(Clone, Default)]
pub(crate) struct Moved {
    pub agents: BTreeSet<u64>,
    pub threads: BTreeSet<u64>,
    pub armed: BTreeSet<u64>,
    pub accounts: BTreeSet<u64>,
    pub files: bool,
    pub pool: bool,
    pub windows: bool,
}

impl Moved {
    pub(crate) fn is_empty(&self) -> bool {
        let conversations = self.threads.is_empty() && self.armed.is_empty();
        let agents = !self.pool && !self.names_a_setup();
        conversations && agents
    }

    // whether an agent's setup may read otherwise
    pub(crate) fn names_a_setup(&self) -> bool {
        let named = !self.agents.is_empty() || !self.accounts.is_empty();
        named || self.files || self.windows
    }

    pub(crate) fn merge(&mut self, other: Moved) {
        self.agents.extend(other.agents);
        self.threads.extend(other.threads);
        self.armed.extend(other.armed);
        self.accounts.extend(other.accounts);
        self.files |= other.files;
        self.pool |= other.pool;
        self.windows |= other.windows;
    }
}

/// What was read again for what moved: each card (`None` once it is no agent), account and
/// conversation read alone, the agents whose configuration file moved, the final error of each
/// conversation read, by its agent, and the waits of the agents whose own moved.
#[derive(Default)]
pub(crate) struct Landed {
    pub cards: Vec<(u64, Option<harness_contract::AgentCard>)>,
    pub accounts: Vec<identity_contract::Account>,
    pub files: Vec<(u64, ConfigFile)>,
    pub configured: BTreeSet<u64>,
    pub sessions: Vec<SessionRow>,
    pub failing: Vec<(u64, Standing)>,
    pub waits: Vec<(u64, WaitsNotOver)>,
}

pub(crate) struct ConfigAt {
    pub agent: u64,
    // none for an agent kept outside harness, which has no such file
    pub path: Option<String>,
    pub snapshot: Option<BlobId>,
    pub file: Option<ConfigFile>,
}

pub(crate) type Configs = Vec<ConfigAt>;
pub(crate) type Serving = Vec<(u64, String, Option<usize>)>;

pub(crate) async fn cards_of(
    host: Host,
    rooms: Rooms,
    moved: Moved,
    configs: Configs,
    serving: Serving,
) -> Result<Landed, Error> {
    let Moved {
        mut agents,
        threads,
        armed,
        accounts,
        files,
        pool,
        windows,
    } = moved;
    let known: BTreeSet<u64> = configs.iter().map(|held| held.agent).collect();
    let mut landed = Landed::default();
    let conversations: Vec<u64> = threads.union(&armed).copied().collect();
    if !conversations.is_empty() {
        landed.sessions = named(&host, conversations).await?;
        let places = landed.sessions.iter().map(|row| &row.session.row.place);
        let channels = places.filter_map(|place| room_of(place));
        name_rooms(&host, &rooms, channels.collect()).await?;
        let failing = crate::stats::failing_in(&host, &rooms, &landed.sessions).await?;
        let agents = landed.sessions.iter().map(|row| row.session.row.agent);
        landed.failing = agents.zip(failing).collect();
    }
    let mut waiting = BTreeSet::new();
    for row in &landed.sessions {
        let thread = &row.session.row;
        if !known.contains(&thread.agent) {
            agents.insert(thread.agent);
        }
        if armed.contains(&thread.id) {
            waiting.insert(thread.agent);
        }
    }
    if files {
        for held in configs {
            let Some(path) = held.path else {
                continue;
            };
            let was = match (held.file, held.snapshot) {
                (Some(file), _) => file,
                (None, Some(snapshot)) => config_file(&host, &path, Some(snapshot)).await?,
                (None, None) => Ok(None),
            };
            let now = config_file(&host, &path, None).await?;
            if now != was {
                agents.insert(held.agent);
                landed.configured.insert(held.agent);
            }
            landed.files.push((held.agent, now));
        }
    }
    if pool {
        let providers: BTreeSet<&str> = serving.iter().map(|(_, by, _)| by.as_str()).collect();
        for provider in providers {
            let now = Some(served(&host, provider).await?);
            let served_by = serving.iter().filter(|(_, by, _)| *by == provider);
            let moved_agents = served_by.filter(|(_, _, held)| *held != now);
            agents.extend(moved_agents.map(|(agent, _, _)| *agent));
        }
    }
    if windows {
        agents.extend(serving.iter().map(|(agent, _, _)| *agent));
    }
    agents.extend(accounts.intersection(&known));
    let new: Vec<u64> = agents.difference(&known).copied().collect();
    waiting.extend(&new);
    for number in accounts.iter().chain(&new).copied() {
        let account = host.query(identity_contract::ask::Get { number }).await?;
        landed.accounts.extend(account);
    }
    for agent in agents {
        let card = host
            .query(harness_contract::ask::AgentCard { agent })
            .await?;
        if let Some(card) = &card {
            let spoken = card.newest.iter().chain(&card.asking);
            let channels = spoken.filter_map(|said| room_of(&said.thread.place));
            name_rooms(&host, &rooms, channels.collect()).await?;
        }
        landed.cards.push((agent, card.map(|card| *card)));
    }
    for agent in new {
        for failing in crate::stats::failing_of(&host, &rooms, agent).await? {
            let standing = (failing.error.thread, Some(failing));
            landed.failing.push((agent, standing));
        }
    }
    for agent in waiting {
        landed.waits.push((agent, not_over(&host, agent).await?));
    }
    Ok(landed)
}

pub(crate) async fn named(host: &Host, conversations: Vec<u64>) -> Result<Vec<SessionRow>, Error> {
    host.query_all(|after| harness_contract::ask::SessionRows {
        of: SessionsOf::Named {
            conversations: conversations.clone(),
        },
        page: page(after),
    })
    .await
}

// files' own answers of a path; any other refusal is a read that did not reach it
fn answered_by_files(refusal: &Error) -> bool {
    use files_contract::code;
    matches!(
        refusal.code.as_str(),
        code::INVALID_INPUT | code::NOT_FOUND | code::UNAUTHORIZED | code::CORRUPT
    )
}

async fn config_file(host: &Host, path: &str, at: Option<BlobId>) -> Result<ConfigFile, Error> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at,
    };
    let (_, entry) = match host.query(stat).await {
        Ok(stat) => stat,
        Err(refusal) if answered_by_files(&refusal) => return Ok(Err(refusal)),
        Err(refusal) => return Err(refusal),
    };
    Ok(Ok(entry.and_then(|entry| match entry.node {
        files_contract::Node::File { file, .. } => Some(file),
        files_contract::Node::Dir { .. } | files_contract::Node::Symlink { .. } => None,
    })))
}

fn snapshot_of(setup: &mut AgentSetup) -> Option<&mut BlobId> {
    match &mut setup.configured {
        harness_contract::Configured::Provided { snapshot, .. }
        | harness_contract::Configured::Unprovided { snapshot, .. }
        | harness_contract::Configured::Malformed { snapshot, .. } => Some(snapshot),
        harness_contract::Configured::External
        | harness_contract::Configured::Unreadable { .. } => None,
    }
}

// a card is read at the newest snapshot of files, which moves whatever file was written
fn reads_otherwise(held: &AgentSetup, now: &AgentSetup) -> bool {
    let (mut held, mut now) = (held.clone(), now.clone());
    let snapshots = snapshot_of(&mut held).zip(snapshot_of(&mut now));
    if let Some((held, now)) = snapshots {
        *held = *now;
    }
    held != now
}

/// What the cards put in the roster changed: whether it draws otherwise, and the agents whose
/// setup reads otherwise.
pub(crate) struct Changed {
    pub moved: bool,
    pub setups: BTreeSet<u64>,
}

impl Roster {
    pub(crate) fn put(&mut self, landed: Landed) -> Changed {
        let mut moved = false;
        let mut setups = landed.configured;
        self.files.extend(landed.files);
        for account in &landed.accounts {
            moved |= self.named(account);
        }
        for row in &landed.sessions {
            if let Some(card) = self.held(row.session.row.agent) {
                moved |= card.spoke(row);
            }
        }
        for (agent, card) in landed.cards {
            let at = (self.agents.iter()).position(|held| held.setup.agent == agent);
            match (at, card) {
                (Some(at), Some(card)) => {
                    let held = &self.agents[at];
                    if reads_otherwise(&held.setup, &card.setup) {
                        setups.insert(agent);
                    }
                    let (name, failing) = (held.name.clone(), held.failing.clone());
                    let card = drawn(card, name, held.note, failing, held.waits.clone());
                    if *held != card {
                        self.agents[at] = card;
                        moved = true;
                    }
                }
                (None, Some(card)) => {
                    let account = landed.accounts.iter().find(|read| read.number == agent);
                    let none = WaitsNotOver {
                        count: 0,
                        newest: None,
                    };
                    let note = account.and_then(note);
                    let card = drawn(card, self.name(agent), note, Vec::new(), none);
                    self.agents.push(card);
                    self.agents.sort_by_key(|held| held.setup.agent);
                    setups.insert(agent);
                    moved = true;
                }
                (Some(at), None) => {
                    self.agents.remove(at);
                    setups.insert(agent);
                    moved = true;
                }
                (None, None) => {}
            }
        }
        for (agent, standing) in landed.failing {
            if let Some(card) = self.held(agent) {
                moved |= put_failing(&mut card.failing, standing);
            }
        }
        for (agent, waits) in landed.waits {
            if let Some(card) = self.held(agent) {
                moved |= card.waits != waits;
                card.waits = waits;
            }
        }
        Changed { moved, setups }
    }

    fn held(&mut self, agent: u64) -> Option<&mut Card> {
        (self.agents.iter_mut()).find(|card| card.setup.agent == agent)
    }

    fn named(&mut self, account: &identity_contract::Account) -> bool {
        let number = account.number;
        let name_moved = self.names.get(&number) != Some(&account.card.name);
        let avatar_moved = self.avatars.get(&number) != account.card.avatar.as_ref();
        if name_moved {
            self.names.insert(number, account.card.name.clone());
        }
        if avatar_moved {
            match account.card.avatar {
                Some(avatar) => self.avatars.insert(number, avatar),
                None => self.avatars.remove(&number),
            };
        }
        let Some(card) = self.held(number) else {
            return name_moved || avatar_moved;
        };
        let note = note(account);
        let card_moved = card.name != account.card.name || card.note != note;
        card.name = account.card.name.clone();
        card.note = note;
        name_moved || avatar_moved || card_moved
    }

    pub(crate) fn configs(&self) -> Configs {
        let snapshot = |card: &Card| match &card.setup.configured {
            harness_contract::Configured::Provided { snapshot, .. }
            | harness_contract::Configured::Unprovided { snapshot, .. }
            | harness_contract::Configured::Malformed { snapshot, .. } => Some(*snapshot),
            harness_contract::Configured::External
            | harness_contract::Configured::Unreadable { .. } => None,
        };
        let path = |card: &Card| match &card.setup.configured {
            harness_contract::Configured::External => None,
            _ => Some(card.setup.path.clone()),
        };
        (self.agents.iter())
            .map(|card| ConfigAt {
                agent: card.setup.agent,
                path: path(card),
                snapshot: snapshot(card),
                file: self.files.get(&card.setup.agent).cloned(),
            })
            .collect()
    }

    pub(crate) fn serving(&self) -> Serving {
        let provider = |card: &Card| match &card.setup.configured {
            harness_contract::Configured::Provided { provider, .. } => Some(provider.clone()),
            _ => None,
        };
        (self.agents.iter())
            .filter_map(|card| Some((card.setup.agent, provider(card)?, card.serving)))
            .collect()
    }
}

pub(crate) fn pool(after: Option<Vec<u8>>) -> model_contract::ask::Accounts {
    model_contract::ask::Accounts { page: page(after) }
}

async fn held_accounts(host: &Host) -> Result<Vec<model_contract::Held>, Error> {
    let read = host.query_all(pool).await;
    match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Ok(Vec::new()),
        read => read,
    }
}

/// How many of `service`'s accounts model holds ready on a node it is placed on.
async fn served(host: &Host, service: &str) -> Result<usize, Error> {
    let asked = model_contract::ask::Ready {
        provider: service.to_owned(),
    };
    Ok(host.query(asked).await? as usize)
}

// how many of `agent`'s waits are not over, on any of its conversations, and the newest of them
async fn not_over(host: &Host, agent: u64) -> Result<WaitsNotOver, Error> {
    host.query(harness_contract::ask::WaitsNotOver { agent })
        .await
}

/// The line `thread`'s agent last set with `thread_topic`, if it set one.
async fn topic(host: &Host, thread: u64) -> Result<Option<String>, Error> {
    host.query(harness_contract::ask::Topic { thread }).await
}

// what `thread`'s turns used and how often it was summarized, as harness keeps it
async fn tally(host: &Host, thread: u64) -> Result<Tally, Error> {
    host.query(harness_contract::ask::Tally { thread }).await
}

async fn file_writers(host: &Host, path: &str) -> Result<Writers, Error> {
    let guarded = host
        .query(files_contract::ask::Guarded {
            path: path.to_owned(),
        })
        .await?;
    let Some(at) = guarded else {
        return Ok(Writers::Anyone);
    };
    let asked = ownership_contract::ask::Effective {
        program: files_contract::PROGRAM.to_owned(),
        key: files_contract::guard_key(&at),
    };
    Ok(match host.query(asked).await? {
        Some(policy) => Writers::Listed {
            at,
            owner: link::listed(&policy.owner),
            list: link::list(&policy.write),
        },
        None => Writers::Anyone,
    })
}

#[derive(PartialEq)]
pub(crate) struct Detail {
    /// `None` once no script hands the account to harness
    pub setup: Option<AgentSetup>,
    pub ownership: Ownership,
    pub config_writers: Option<Writers>,
    /// whether the reader may start its conversations, as harness answers
    pub may_start: bool,
    /// newest first, each with what its turns used
    pub threads: Vec<(ThreadRow, Usage)>,
    /// each conversation's topic, by its id, for those whose agent set one
    pub topics: HashMap<u64, String>,
    /// those of `threads` bound to a place
    pub bound: Vec<u64>,
    pub tools: Vec<ToolInfo>,
    /// those of `threads` whose model asks go unanswered
    pub failing: HashMap<u64, FinalError>,
    pub models: HashMap<u64, ConversationModel>,
    pub agent: u64,
    pub closed: bool,
    pub next: Option<Vec<u8>>,
    pub current: Option<ThreadRow>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub agent: u64,
    pub reader: Option<u64>,
    pub closed: bool,
    pub asked: Option<u64>,
}

impl Detail {
    pub(crate) fn model(&self, thread: &ThreadRow) -> Option<&str> {
        let kept = self
            .models
            .get(&thread.id)
            .and_then(|row| row.kept.as_ref());
        if let Some(kept) = kept {
            return Some(&kept.model);
        }
        if thread.closed {
            return None;
        }
        let (_, config) = self.setup.as_ref()?.configured.config()?;
        Some(&config.model)
    }

    fn took(&mut self, page: PageResponse<SessionRow>) {
        for row in page.items {
            let listed = self.noted(row);
            self.threads.push(listed);
        }
        self.next = page.next;
    }

    // what a row says beside its conversation, kept by the conversation's number
    fn noted(&mut self, row: SessionRow) -> (ThreadRow, Usage) {
        let SessionRow {
            session,
            bound,
            error,
        } = row;
        let id = session.row.id;
        match session.topic {
            Some(topic) => self.topics.insert(id, topic),
            None => self.topics.remove(&id),
        };
        match error {
            Some(error) => self.failing.insert(id, error),
            None => self.failing.remove(&id),
        };
        self.bound.retain(|held| *held != id);
        if bound {
            self.bound.push(id);
        }
        let model = ConversationModel {
            thread: id,
            kept: session.kept,
            window: session.window,
        };
        self.models.insert(id, model);
        let usage = session.tally.map(|tally| tally.usage);
        (session.row, usage.unwrap_or_default())
    }

    // conversations read by number, each put where the list holds it; one whose status moved it
    // off the list goes with the list's own read
    pub(crate) fn moved(&mut self, rows: &[SessionRow]) -> bool {
        let status = status_of(self.closed);
        let mut moved = false;
        for row in rows {
            let thread = &row.session.row;
            if let Some(current) = &mut self.current
                && current.id == thread.id
            {
                moved |= *current != *thread;
                *current = thread.clone();
            }
            let held = (self.threads.iter()).position(|(held, _)| held.id == thread.id);
            if let Some(at) = held.filter(|_| status.admits(thread)) {
                self.threads[at] = self.noted(row.clone());
                moved = true;
            }
        }
        moved
    }

    pub(crate) fn holds(&self, thread: u64) -> bool {
        self.threads.iter().any(|(held, _)| held.id == thread)
    }

    pub(crate) fn apply(&mut self, read: Read) {
        if let Some((setup, current)) = read.setup {
            self.setup = setup;
            self.current = current;
        }
        if let Some((config, may_start)) = read.writers {
            self.config_writers = config;
            self.may_start = may_start;
        }
        if let Some(ownership) = read.ownership {
            self.ownership = ownership;
        }
        if let Some(page) = read.sessions {
            self.threads.clear();
            self.topics.clear();
            self.bound.clear();
            self.failing.clear();
            self.models.clear();
            self.took(page);
        }
        if let Some(page) = read.more {
            self.took(page);
        }
    }
}

/// The parts of an agent's page that blocks moved, gathered until they are read: its setup (with
/// the conversation it is current in), whom it answers, who may write it, and its list of
/// conversations.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Parts {
    pub setup: bool,
    pub answers: bool,
    pub writers: bool,
    pub list: bool,
}

impl Parts {
    const ALL: Parts = Parts {
        setup: true,
        answers: true,
        writers: true,
        list: true,
    };

    pub fn any(self) -> bool {
        self.setup || self.answers || self.writers || self.list
    }

    pub fn add(&mut self, more: Parts) {
        self.setup |= more.setup;
        self.answers |= more.answers;
        self.writers |= more.writers;
        self.list |= more.list;
    }
}

type Setup = (Option<AgentSetup>, Option<ThreadRow>);
type Writing = (Option<Writers>, bool);

// what a read of the moved parts brings
pub(crate) struct Read {
    pub setup: Option<Setup>,
    pub writers: Option<Writing>,
    pub ownership: Option<Ownership>,
    pub sessions: Option<PageResponse<SessionRow>>,
    pub more: Option<PageResponse<SessionRow>>,
}

/// What the page holds that a read of its parts goes on from: its setup, and where its list goes
/// on, with whether that next page is asked for.
#[derive(Default)]
pub(crate) struct Held {
    pub setup: Option<AgentSetup>,
    pub next: Option<Vec<u8>>,
    pub more: bool,
}

fn status_of(closed: bool) -> SessionStatus {
    match closed {
        true => SessionStatus::Closed,
        false => SessionStatus::Live,
    }
}

// who may change the agent's file, and whether the reader may start its conversations
async fn writers(host: &Host, shown: Shown, setup: Option<&AgentSetup>) -> Result<Writing, Error> {
    let Some(setup) = setup else {
        return Ok((None, false));
    };
    let config = async {
        Ok::<_, Error>(match crate::words::runs_here(&setup.configured) {
            true => Some(file_writers(host, &setup.path).await?),
            false => None,
        })
    };
    let may_start = async {
        match shown.reader {
            Some(account) => {
                let agent = shown.agent;
                (host.query(harness_contract::ask::MayStart { agent, account })).await
            }
            None => Ok(false),
        }
    };
    futures::try_join!(config, may_start)
}

async fn about(
    host: &Host,
    shown: Shown,
    moved: Parts,
    held: Option<AgentSetup>,
) -> Result<(Option<Setup>, Option<Writing>), Error> {
    let setup = match moved.setup {
        true => setup(host, shown.agent).await?,
        false => held,
    };
    let writers = async {
        Ok::<_, Error>(match moved.setup || moved.writers {
            true => Some(writers(host, shown, setup.as_ref()).await?),
            false => None,
        })
    };
    let current = setup.as_ref().and_then(|setup| setup.current);
    let current = async {
        Ok::<_, Error>(match current.filter(|_| moved.setup) {
            Some(thread) => host.query(harness_contract::ask::Thread { thread }).await?,
            None => None,
        })
    };
    let (writers, current) = futures::try_join!(writers, current)?;
    Ok((moved.setup.then_some((setup, current)), writers))
}

pub(crate) async fn parts(
    host: Host,
    rooms: Rooms,
    shown: Shown,
    moved: Parts,
    held: Held,
) -> Result<Read, Error> {
    let agent = shown.agent;
    let about = about(&host, shown, moved, held.setup);
    let ownership = async {
        Ok::<_, Error>(match moved.answers {
            true => {
                let answers = host.query(identity_contract::ask::Answers { account: agent });
                Some(answers.await?.unwrap_or(Ownership::Anyone))
            }
            false => None,
        })
    };
    // the list's own rows first, then the page after them: one read owns the list, so a page only
    // continues the rows it came from
    let listed = async {
        let first = match moved.list {
            true => Some(listed_sessions(&host, shown, None, shown.asked).await?),
            false => None,
        };
        let next = match &first {
            Some(page) => page.next.clone(),
            None => held.next,
        };
        let more = match next.filter(|_| held.more) {
            Some(after) => Some(listed_sessions(&host, shown, Some(after), None).await?),
            None => None,
        };
        Ok::<_, Error>((first, more))
    };
    let ((setup, writers), ownership, (sessions, more)) =
        futures::try_join!(about, ownership, listed)?;
    let front = setup.as_ref().and_then(|(setup, _)| setup.as_ref());
    let listen = front.and_then(|setup| setup.configured.config());
    let listen = listen.map_or(&[][..], |(_, config)| &config.listen[..]);
    let rows = sessions.iter().chain(&more).flat_map(|page| &page.items);
    let places = rows.filter_map(|row| room_of(&row.session.row.place));
    let channels = places.chain(listen.iter().map(String::as_str));
    name_rooms(&host, &rooms, channels.collect()).await?;
    Ok(Read {
        setup,
        writers,
        ownership,
        sessions,
        more,
    })
}

pub(crate) async fn detail(host: Host, rooms: Rooms, shown: Shown) -> Result<Detail, Error> {
    let tools = host.query(harness_contract::ask::Tools);
    let every = parts(host.clone(), rooms, shown, Parts::ALL, Held::default());
    let (tools, every) = futures::try_join!(tools, every)?;
    let mut detail = Detail {
        setup: None,
        ownership: Ownership::Anyone,
        config_writers: None,
        may_start: false,
        threads: Vec::new(),
        topics: HashMap::new(),
        bound: Vec::new(),
        tools,
        failing: HashMap::new(),
        models: HashMap::new(),
        agent: shown.agent,
        closed: shown.closed,
        next: None,
        current: None,
    };
    detail.apply(every);
    Ok(detail)
}

async fn listed_sessions(
    host: &Host,
    shown: Shown,
    after: Option<Vec<u8>>,
    limit: Option<u64>,
) -> Result<PageResponse<SessionRow>, Error> {
    let of = SessionsOf::Listed {
        agent: shown.agent,
        status: status_of(shown.closed),
    };
    let page = PageRequest { after, limit };
    host.query(harness_contract::ask::SessionRows { of, page })
        .await
}

async fn final_error(host: &Host, thread: u64) -> Result<Option<FinalError>, Error> {
    let rows = named(host, vec![thread]).await?;
    Ok(rows.into_iter().find_map(|row| row.error))
}

#[derive(PartialEq)]
pub(crate) struct Transcript {
    pub thread: ThreadRow,
    pub frames: Vec<Frame>,
    pub from: u64,
    // when the conversation's first frame was written: when it opened
    pub first: Option<u64>,
    /// the input waiting behind the loop
    pub held: Vec<Body>,
    /// the frames left out of the model's view, which it reads in parts
    pub withheld: Vec<WithheldFrame>,
    pub setup: Option<AgentSetup>,
    pub partial: Option<Partial>,
    pub reply: u64,
    pub topic: Option<String>,
    pub tally: Tally,
    // harness's model calls still open that the conversation waits on
    pub waits: Vec<Wait>,
    // the window its general input waits out before a turn, while one is open
    // what its agent waits for (`wait_for`), each until it is over
    pub armed: Vec<WaitRow>,
    pub failing: Option<FinalError>,
}

impl Transcript {
    pub fn reach(&self) -> Option<harness_contract::Reached<'_>> {
        self.setup
            .as_ref()
            .and_then(|setup| setup.configured.reached())
    }

    pub fn threshold(&self) -> Option<u64> {
        self.setup.as_ref()?.configured.compact_at()
    }

    // the frame after those read
    pub fn next(&self) -> u64 {
        self.from + self.frames.len() as u64
    }

    pub fn reaches_the_tail(&self) -> bool {
        self.next() > self.thread.frames
    }

    pub fn joined(&mut self, mut read: Vec<Frame>) {
        let (Some(first), Some(last)) = (read.first(), read.last()) else {
            return;
        };
        let ends_where_the_run_starts = last.seq + 1 == self.from;
        let starts_where_the_run_ends = first.seq == self.next();
        match (ends_where_the_run_starts, starts_where_the_run_ends) {
            (true, _) => {
                read.append(&mut self.frames);
                self.frames = read;
            }
            (false, true) => self.frames.append(&mut read),
            (false, false) => self.frames = read,
        }
        self.from = self.frames.first().map_or(self.from, |frame| frame.seq);
        self.opened();
    }

    pub fn keep(&mut self, held: RangeInclusive<u64>) -> bool {
        let before = self.frames.len();
        self.frames.retain(|frame| held.contains(&frame.seq));
        let start = *held.start();
        self.from = self.frames.first().map_or(start, |frame| frame.seq);
        self.frames.len() != before
    }

    pub fn release_run(&mut self) -> Run {
        Run {
            thread: self.thread.id,
            from: self.from,
            frames: std::mem::take(&mut self.frames),
        }
    }

    pub fn hold_run(&mut self, run: Run) {
        if run.thread != self.thread.id {
            return;
        }
        self.from = run.from;
        self.frames = run.frames;
        self.opened();
    }

    pub fn seen(&self) -> Option<harness_contract::PieceAt> {
        let partial = self.partial.as_ref()?;
        let seq = partial.next_seq.checked_sub(1)?;
        Some(harness_contract::PieceAt {
            reply: self.reply,
            seq,
        })
    }

    fn drafted(&mut self, drafted: Option<Drafted>) {
        let Some(drafted) = drafted else {
            self.partial = None;
            return;
        };
        let held = self
            .partial
            .as_ref()
            .filter(|_| self.reply == drafted.reply);
        let grown = harness_contract::grown_partial(held, &drafted.head, &drafted.pieces);
        self.partial = Some(grown);
        self.reply = drafted.reply;
    }

    pub fn moved(&mut self, delta: Delta) {
        if let Some(thread) = delta.thread {
            self.thread = thread;
        }
        if let Some(held) = delta.held {
            self.held = held;
        }
        if let Some(withheld) = delta.withheld {
            self.withheld = withheld;
        }
        if let Some(drafted) = delta.partial {
            self.drafted(drafted);
        }
        if let Some(topic) = delta.topic {
            self.topic = topic;
        }
        if let Some(tally) = delta.tally {
            self.tally = tally;
        }
        if let Some(waits) = delta.waits {
            self.waits = waits;
        }
        if let Some(armed) = delta.armed {
            self.armed = armed;
        }
        if let Some(failing) = delta.failing {
            self.failing = failing;
        }
        if let Some(setup) = delta.setup {
            self.setup = setup;
        }
    }

    fn opened(&mut self) {
        if self.first.is_none() {
            let first = self.frames.first().filter(|frame| frame.seq == 1);
            self.first = first.map(|frame| frame.time);
        }
    }
}

// when `thread`'s first frame was written
async fn opened_at(host: &Host, thread: u64) -> Result<Option<u64>, Error> {
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
    let asked = harness_contract::ask::FramesFrom {
        thread,
        from: 1,
        page: first,
    };
    let opened = host.query(asked).await?;
    Ok(opened.items.first().map(|frame| frame.time))
}

pub(crate) struct Run {
    thread: u64,
    from: u64,
    frames: Vec<Frame>,
}

pub(crate) async fn transcript(
    host: Host,
    id: u64,
    rooms: Rooms,
) -> Result<Option<Transcript>, Error> {
    let Some(thread) = host
        .query(harness_contract::ask::Thread { thread: id })
        .await?
    else {
        return Ok(None);
    };
    let (first, _, held, withheld, drafted, topic, tally, setup, waits, armed, failing) = futures::try_join!(
        opened_at(&host, id),
        name_rooms(&host, &rooms, room_of(&thread.place).into_iter().collect()),
        host.query(harness_contract::ask::Held { thread: id }),
        host.query(harness_contract::ask::Withheld { thread: id }),
        partial_since(&host, id, None),
        topic(&host, id),
        tally(&host, id),
        card(&host, id),
        waits(&host, &thread),
        armed(&host, id),
        final_error(&host, id),
    )?;
    let reply = drafted.as_ref().map_or(0, |drafted| drafted.reply);
    let partial = drafted
        .map(|drafted| harness_contract::grown_partial(None, &drafted.head, &drafted.pieces));
    Ok(Some(Transcript {
        frames: Vec::new(),
        from: thread.frames + 1,
        thread,
        first,
        held,
        withheld,
        setup,
        partial,
        reply,
        topic,
        tally,
        waits,
        armed,
        failing,
    }))
}

// the waits `thread`'s agent armed there that are not over
async fn armed(host: &Host, thread: u64) -> Result<Vec<WaitRow>, Error> {
    host.query_all(|after| harness_contract::ask::Armed {
        thread,
        page: page(after),
    })
    .await
}

// what blocks wrote to the open conversation, gathered until it is read
#[derive(Default)]
pub(crate) struct Touched {
    pub row: bool,
    pub frames: bool,
    pub calls: BTreeSet<String>,
    pub held: bool,
    pub withheld: bool,
    pub partial: bool,
    pub topic: bool,
    pub tally: bool,
    pub setup: bool,
    pub armed: bool,
    pub failing: bool,
}

impl Touched {
    pub fn any(&self) -> bool {
        self.row
            || self.frames
            || !self.calls.is_empty()
            || self.held
            || self.withheld
            || self.partial
            || self.topic
            || self.tally
            || self.setup
            || self.armed
            || self.failing
    }

    pub fn add(&mut self, more: Touched) {
        self.row |= more.row;
        self.frames |= more.frames;
        self.calls.extend(more.calls);
        self.held |= more.held;
        self.withheld |= more.withheld;
        self.partial |= more.partial;
        self.topic |= more.topic;
        self.tally |= more.tally;
        self.setup |= more.setup;
        self.armed |= more.armed;
        self.failing |= more.failing;
    }
}

// what a read of the touched parts brings: the row always, each other part when touched
pub(crate) struct Delta {
    pub thread: Option<ThreadRow>,
    pub held: Option<Vec<Body>>,
    pub withheld: Option<Vec<WithheldFrame>>,
    pub partial: Option<Option<Drafted>>,
    pub topic: Option<Option<String>>,
    pub tally: Option<Tally>,
    pub setup: Option<Option<AgentSetup>>,
    pub waits: Option<Vec<Wait>>,
    pub armed: Option<Vec<WaitRow>>,
    pub failing: Option<Option<FinalError>>,
}

pub(crate) async fn delta(
    host: Host,
    id: u64,
    touched: Touched,
    seen: Option<harness_contract::PieceAt>,
) -> Result<Delta, Error> {
    let thread = host
        .query(harness_contract::ask::Thread { thread: id })
        .await?;
    // a wait starts or ends only with a write to the row or to a call: model's writes alone
    // move none
    let moved = touched.row || !touched.calls.is_empty();
    let waits = match (&thread, moved) {
        (Some(row), true) => Some(waits(&host, row).await?),
        _ => None,
    };
    let held = match touched.held {
        true => Some(
            host.query(harness_contract::ask::Held { thread: id })
                .await?,
        ),
        false => None,
    };
    let withheld = match touched.withheld {
        true => Some(
            host.query(harness_contract::ask::Withheld { thread: id })
                .await?,
        ),
        false => None,
    };
    let partial = match touched.partial {
        true => Some(partial_since(&host, id, seen).await?),
        false => None,
    };
    let topic = match touched.topic {
        true => Some(topic(&host, id).await?),
        false => None,
    };
    let tally = match touched.tally {
        true => Some(tally(&host, id).await?),
        false => None,
    };
    let setup = match touched.setup {
        true => Some(card(&host, id).await?),
        false => None,
    };
    let armed = match touched.armed {
        true => Some(armed(&host, id).await?),
        false => None,
    };
    let failing = match touched.failing {
        true => Some(final_error(&host, id).await?),
        false => None,
    };
    Ok(Delta {
        thread,
        held,
        withheld,
        partial,
        topic,
        tally,
        setup,
        waits,
        armed,
        failing,
    })
}

pub(crate) async fn frames(
    host: Host,
    thread: u64,
    from: u64,
    count: u64,
) -> Result<Vec<Frame>, Error> {
    let span = PageRequest {
        after: None,
        limit: Some(count),
    };
    let asked = harness_contract::ask::FramesFrom {
        thread,
        from,
        page: span,
    };
    Ok(host.query(asked).await?.items)
}

// a provider's own models as harness last listed them
#[derive(PartialEq)]
pub(crate) struct Offered {
    pub provider: String,
    pub models: Vec<ProviderModel>,
}

pub(crate) async fn models(host: Host, provider: String) -> Result<Offered, Error> {
    let models = host
        .query_all(|after| harness_contract::ask::ProviderModels {
            provider: provider.clone(),
            page: page(after),
        })
        .await?;
    Ok(Offered { provider, models })
}

// a provider model holds accounts for, which a setup form picks from: how many accounts it holds
// and how many of them are ready now
#[derive(PartialEq)]
pub(crate) struct Provided {
    pub provider: String,
    pub accounts: usize,
    pub serving: usize,
}

pub(crate) async fn providers(host: Host) -> Result<Vec<Provided>, Error> {
    let mut providers: Vec<Provided> = Vec::new();
    for held in held_accounts(&host).await? {
        let provider = held.account.provider;
        match providers
            .iter_mut()
            .find(|known| known.provider == provider)
        {
            Some(known) => known.accounts += 1,
            None => providers.push(Provided {
                provider,
                accounts: 1,
                serving: 0,
            }),
        }
    }
    for provided in &mut providers {
        provided.serving = served(&host, &provided.provider).await?;
    }
    providers.sort_by(|a, b| a.provider.cmp(&b.provider));
    Ok(providers)
}

pub(crate) async fn file(host: &Host, path: &str, at: Option<BlobId>) -> Result<Vec<u8>, String> {
    let said = |refusal: Error| design::sentence(&refusal);
    let mut found = config_file(host, path, at).await.map_err(said)?;
    let gone_at_the_snapshot = at.is_some()
        && match &found {
            Ok(object) => object.is_none(),
            Err(refusal) => refusal.code == files_contract::code::NOT_FOUND,
        };
    if gone_at_the_snapshot {
        found = config_file(host, path, None).await.map_err(said)?;
    }
    let Some(object) = found.map_err(said)? else {
        return Err(format!("No file is at {path}."));
    };
    let bytes = view::pictures::read_blob(host, &object)
        .await
        .map_err(said)?;
    let file: files_contract::FileObj = abi::decode(&bytes).map_err(|refusal| refusal.sentence)?;
    let pieces =
        (file.pieces(0, file.size)).map_err(|index| format!("{path} lacks chunk {index}."))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces)
        .await
        .map_err(said)
}

/// The thread at `place`: the open one, else the last one there.
pub(crate) async fn thread_at(host: Host, agent: u64, place: String) -> Result<Option<u64>, Error> {
    let asked = harness_contract::ask::ThreadAt { agent, place };
    Ok(host.query(asked).await?.map(|thread| thread.id))
}

// one of harness's model calls still open: what it waits for, at which node or in the queue, since when
#[derive(PartialEq)]
pub(crate) struct Wait {
    pub id: u64,
    pub node: Option<Vec<u8>>,
    pub made: u64,
    pub on: Awaited,
}

// what `thread` waits on at model, read only while it waits: a turn's reply and a summary come by
// a delivery that names the conversation
pub(crate) async fn waits(host: &Host, thread: &ThreadRow) -> Result<Vec<Wait>, Error> {
    if thread.closed {
        return Ok(Vec::new());
    }
    let id = thread.id;
    let (delivery, summary) = match thread.asking {
        Asking::Idle | Asking::Running => return Ok(Vec::new()),
        Asking::Learning => return learning(host).await,
        Asking::Asked { .. } => {
            let deliver = harness_contract::streamed_batch_as(id);
            (model_contract::Delivery::Batches { deliver }, false)
        }
        Asking::Compacting { .. } => {
            let deliver = harness_contract::streamed_as(id);
            (model_contract::Delivery::Events { deliver }, true)
        }
    };
    let mut names = view::renamed::Names::default();
    let runs_as = names.now(host, harness_contract::PROGRAM).await?;
    let requester = runs_as.unwrap_or_else(|| harness_contract::PROGRAM.to_owned());
    let open = host
        .query_all(|after| model_contract::ask::DeliveringCalls {
            requester: requester.clone(),
            delivery: delivery.clone(),
            page: page(after),
        })
        .await;
    let open = match open {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
        open => open?,
    };
    let waits = open.into_iter().map(|call| Wait {
        id: call.id,
        node: call.node,
        made: call.since,
        on: match summary {
            true => Awaited::Summary,
            false => Awaited::Reply { thread: id },
        },
    });
    Ok(waits.collect())
}

// a model's window is asked for whole, by no delivery, once for each model harness meets: of the
// calls named to every node that holds an account and the calls in the queue, those that ask one
async fn learning(host: &Host) -> Result<Vec<Wait>, Error> {
    let mut nodes: Vec<Vec<u8>> = Vec::new();
    for held in held_accounts(host).await? {
        if !nodes.contains(&held.account.node) {
            nodes.push(held.account.node);
        }
    }
    let mut open = Vec::new();
    for node in nodes {
        let named = host
            .query_all(|after| model_contract::ask::Calls {
                node: node.clone(),
                page: page(after),
            })
            .await?;
        for row in named {
            let place = (row.id, Some(row.node), row.assigned);
            open.push((place, row.requester, row.ask, row.delivery));
        }
    }
    let queued = host
        .query_all(|after| model_contract::ask::Queued { page: page(after) })
        .await?;
    for row in queued {
        let place = (row.id, None, row.made);
        open.push((place, row.requester, row.ask, row.delivery));
    }
    let mut names = view::renamed::Names::default();
    let mut waits = Vec::new();
    for ((id, node, made), requester, ask, delivery) in open {
        if !names
            .same(host, &requester, harness_contract::PROGRAM)
            .await?
        {
            continue;
        }
        let Ok(ask) = abi::decode::<model_contract::Ask>(&ask) else {
            continue;
        };
        if let Some(on @ Awaited::Window { .. }) = harness_contract::awaited(&ask.head, &delivery) {
            waits.push(Wait { id, node, made, on });
        }
    }
    Ok(waits)
}

#[derive(PartialEq)]
pub(crate) struct Drafted {
    pub reply: u64,
    pub head: Partial,
    pub pieces: Vec<harness_contract::Piece>,
}

async fn partial_since(
    host: &Host,
    thread: u64,
    seen: Option<harness_contract::PieceAt>,
) -> Result<Option<Drafted>, Error> {
    let mut after = seen;
    loop {
        let mut pages: Vec<harness_contract::PartialDelta> = Vec::new();
        let mut cursor = None;
        loop {
            let asked = harness_contract::ask::PartialSince {
                thread,
                after: after.clone(),
                page: page(cursor),
            };
            let Some(delta) = host.query(asked).await? else {
                return Ok(None);
            };
            cursor = delta.pieces.next.clone();
            pages.push(delta);
            if cursor.is_none() {
                break;
            }
        }
        let reply = pages[0].reply;
        if pages.iter().any(|delta| delta.reply != reply) {
            after = None;
            continue;
        }
        let mut pieces = Vec::new();
        let mut head = None;
        for delta in pages {
            pieces.extend(delta.pieces.items);
            head = Some(delta.head);
        }
        let Some(head) = head else {
            return Ok(None);
        };
        return Ok(Some(Drafted {
            reply,
            head,
            pieces,
        }));
    }
}
