//! Every read the screens make: the roster (harness's cards, the accounts, the rooms
//! its conversations sit in), one agent in full (who writes, topics, tallies, bound
//! conversations), one transcript as far as its list shows it, the models and services.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ops::RangeInclusive;
use std::rc::Rc;

use access_contract::Writers;
use harness::{
    AgentSetup, Asking, Awaited, BlobId, Body, ConversationModel, FinalError, Frame, PageResponse,
    Partial, ProviderModel, Session, SessionStatus, Spoken, Tally, ThreadRow, ToolInfo, Usage,
    WaitRow, WaitsNotOver, WithheldFrame,
};
use identity::{Ownership, PageRequest};
use policy_view::link;
use view::prelude::*;

use crate::stats::Failing;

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
    pub files: HashMap<u64, Option<BlobId>>,
}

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
    host.query(harness::ask::Agent { agent }).await
}

// what a list or a conversation shows of an agent: its setup without its system prompt, which
// only the agent's own screen reads (`setup`)
async fn card(host: &Host, thread: u64) -> Result<Option<AgentSetup>, Error> {
    host.query(harness::ask::ThreadCard { thread }).await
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
            .filter(|id| !chat::is_direct(id) && !named.contains_key(*id));
        unnamed.map(str::to_owned).collect()
    };
    if ids.is_empty() {
        return Ok(());
    }
    let asked = chat::ask::Names {
        ids: ids.into_iter().collect(),
    };
    let names = host.query(asked).await?;
    rooms.borrow_mut().extend(names);
    Ok(())
}

// every room's name, for the setup's room finder, which searches them all
pub(crate) async fn every_room(host: Host, rooms: Rooms) -> Result<(), Error> {
    let every = host
        .query_all(|after| chat::ask::Channels { page: page(after) })
        .await?;
    let named = every
        .into_iter()
        .map(|info| (info.channel.id, info.channel.name));
    rooms.borrow_mut().extend(named);
    Ok(())
}

pub(crate) async fn roster(host: Host, rooms: Rooms, now: Rc<Cell<u64>>) -> Result<Roster, Error> {
    let accounts = host
        .query_all(|after| identity::ask::List { page: page(after) })
        .await?;
    let cards = host
        .query_all(|after| harness::ask::Cards { page: page(after) })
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
            drawn(card, account, failing, waits)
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

fn drawn(
    card: harness::AgentCard,
    account: Option<&identity::Account>,
    failing: Vec<Failing>,
    waits: WaitsNotOver,
) -> Card {
    let number = card.setup.agent;
    Card {
        name: account.map_or_else(
            || format!("account {number}"),
            |account| account.card.name.clone(),
        ),
        note: account.and_then(|account| view::design::note(&account.kind())),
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

/// What blocks wrote that the roster draws, gathered until it is read: the agents named, the
/// conversations whose agent is read with them, the accounts renamed, and whether files or
/// model moved under the cards.
#[derive(Clone, Default)]
pub(crate) struct Moved {
    pub agents: BTreeSet<u64>,
    pub threads: BTreeSet<u64>,
    pub accounts: BTreeSet<u64>,
    pub files: bool,
    pub providers: BTreeSet<String>,
}

impl Moved {
    pub(crate) fn is_empty(&self) -> bool {
        let named = self.agents.is_empty() && self.threads.is_empty() && self.accounts.is_empty();
        named && !self.files && self.providers.is_empty()
    }

    pub(crate) fn merge(&mut self, other: Moved) {
        self.agents.extend(other.agents);
        self.threads.extend(other.threads);
        self.accounts.extend(other.accounts);
        self.files |= other.files;
        self.providers.extend(other.providers);
    }
}

/// The cards and accounts read again for what moved: each card read alone (`None` once it is no
/// agent), and each account renamed.
#[derive(Default)]
pub(crate) struct Landed {
    pub cards: Vec<(u64, Option<Card>)>,
    pub accounts: Vec<identity::Account>,
    pub files: Vec<(u64, Option<BlobId>)>,
}

pub(crate) struct ConfigAt {
    pub agent: u64,
    pub path: String,
    pub snapshot: Option<BlobId>,
    pub file: Option<Option<BlobId>>,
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
        accounts,
        files,
        providers,
    } = moved;
    if !threads.is_empty() {
        let places = host
            .query_all(|after| harness::ask::ThreadPlaces {
                conversations: threads.iter().copied().collect(),
                page: page(after),
            })
            .await?;
        agents.extend(places.iter().map(|place| place.agent));
    }
    let mut landed = Landed::default();
    if files {
        for held in configs {
            let was = match (held.file, held.snapshot) {
                (Some(file), _) => file,
                (None, Some(snapshot)) => config_file(&host, &held.path, Some(snapshot)).await?,
                (None, None) => None,
            };
            let now = config_file(&host, &held.path, None).await?;
            if now != was {
                agents.insert(held.agent);
            }
            landed.files.push((held.agent, now));
        }
    }
    for provider in providers {
        let now = Some(served(&host, &provider).await?);
        let served_by = serving.iter().filter(|(_, by, _)| *by == provider);
        let moved_agents = served_by.filter(|(_, _, held)| *held != now);
        agents.extend(moved_agents.map(|(agent, _, _)| *agent));
    }
    for number in accounts.iter().chain(agents.iter()).copied() {
        let account = host.query(identity::ask::Get { number }).await?;
        landed.accounts.extend(account);
    }
    for agent in agents {
        let account = landed
            .accounts
            .iter()
            .find(|account| account.number == agent);
        let card = card_of(&host, &rooms, agent, account).await?;
        landed.cards.push((agent, card));
    }
    Ok(landed)
}

async fn card_of(
    host: &Host,
    rooms: &Rooms,
    agent: u64,
    account: Option<&identity::Account>,
) -> Result<Option<Card>, Error> {
    let Some(card) = host.query(harness::ask::AgentCard { agent }).await? else {
        return Ok(None);
    };
    let failing = crate::stats::failing_of(host, rooms, agent).await?;
    let waits = not_over(host, agent).await?;
    let spoken = card.newest.iter().chain(&card.asking);
    let channels = spoken.filter_map(|said| room_of(&said.thread.place));
    name_rooms(host, rooms, channels.collect()).await?;
    Ok(Some(drawn(*card, account, failing, waits)))
}

async fn config_file(host: &Host, path: &str, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    let stat = files::ask::Stat {
        path: path.to_owned(),
        at,
    };
    let (_, entry) = match host.query(stat).await {
        Ok(stat) => stat,
        Err(refusal) => {
            let gone_at_the_snapshot = at.is_some() && refusal.code == files::code::NOT_FOUND;
            if gone_at_the_snapshot {
                return Ok(None);
            }
            return Err(refusal);
        }
    };
    Ok(entry.and_then(|entry| match entry.node {
        files::Node::File { file, .. } => Some(file),
        files::Node::Dir { .. } | files::Node::Symlink { .. } => None,
    }))
}

impl Roster {
    pub(crate) fn put(&mut self, landed: Landed) -> (bool, Vec<u64>) {
        let mut moved = false;
        self.files.extend(landed.files);
        let cards: Vec<u64> = landed.cards.iter().map(|(agent, _)| *agent).collect();
        let mut stale = Vec::new();
        for account in landed.accounts {
            let drawn = self
                .agents
                .iter()
                .find(|card| card.setup.agent == account.number);
            let redrawn = drawn.is_some_and(|card| {
                card.name != account.card.name || card.note != view::design::note(&account.kind())
            });
            let card_drawn_stale = redrawn && !cards.contains(&account.number);
            if card_drawn_stale {
                stale.push(account.number);
            }
            moved |= self.named(account);
        }
        for (agent, card) in landed.cards {
            let at = self
                .agents
                .iter()
                .position(|held| held.setup.agent == agent);
            match (at, card) {
                (Some(at), Some(card)) if self.agents[at] == card => {}
                (Some(at), Some(card)) => {
                    self.agents[at] = card;
                    moved = true;
                }
                (None, Some(card)) => {
                    self.agents.push(card);
                    self.agents.sort_by_key(|held| held.setup.agent);
                    moved = true;
                }
                (Some(at), None) => {
                    self.agents.remove(at);
                    moved = true;
                }
                (None, None) => {}
            }
        }
        (moved, stale)
    }

    fn named(&mut self, account: identity::Account) -> bool {
        let number = account.number;
        let name_moved = self.names.get(&number) != Some(&account.card.name);
        let avatar_moved = self.avatars.get(&number) != account.card.avatar.as_ref();
        if name_moved {
            self.names.insert(number, account.card.name);
        }
        if avatar_moved {
            match account.card.avatar {
                Some(avatar) => self.avatars.insert(number, avatar),
                None => self.avatars.remove(&number),
            };
        }
        name_moved || avatar_moved
    }

    pub(crate) fn configs(&self) -> Configs {
        let snapshot = |card: &Card| match &card.setup.configured {
            harness::Configured::Provided { snapshot, .. }
            | harness::Configured::Unprovided { snapshot, .. }
            | harness::Configured::Malformed { snapshot, .. } => Some(*snapshot),
            harness::Configured::External | harness::Configured::Unreadable { .. } => None,
        };
        (self.agents.iter())
            .map(|card| ConfigAt {
                agent: card.setup.agent,
                path: card.setup.path.clone(),
                snapshot: snapshot(card),
                file: self.files.get(&card.setup.agent).copied(),
            })
            .collect()
    }

    pub(crate) fn serving(&self) -> Serving {
        let provider = |card: &Card| match &card.setup.configured {
            harness::Configured::Provided { provider, .. } => Some(provider.clone()),
            _ => None,
        };
        (self.agents.iter())
            .filter_map(|card| Some((card.setup.agent, provider(card)?, card.serving)))
            .collect()
    }
}

async fn held_accounts(host: &Host) -> Result<Vec<model::Held>, Error> {
    let read = host
        .query_all(|after| model::ask::Accounts { page: page(after) })
        .await;
    match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Ok(Vec::new()),
        read => read,
    }
}

/// How many of `service`'s accounts model holds ready on a node it is placed on.
async fn served(host: &Host, service: &str) -> Result<usize, Error> {
    let asked = model::ask::Ready {
        provider: service.to_owned(),
    };
    Ok(host.query(asked).await? as usize)
}

// how many of `agent`'s waits are not over, on any of its conversations, and the newest of them
async fn not_over(host: &Host, agent: u64) -> Result<WaitsNotOver, Error> {
    host.query(harness::ask::WaitsNotOver { agent }).await
}

/// The line `thread`'s agent last set with `thread_topic`, if it set one.
async fn topic(host: &Host, thread: u64) -> Result<Option<String>, Error> {
    host.query(harness::ask::Topic { thread }).await
}

// what `thread`'s turns used and how often it was summarized, as harness keeps it
async fn tally(host: &Host, thread: u64) -> Result<Tally, Error> {
    host.query(harness::ask::Tally { thread }).await
}

async fn owned_writers(
    host: &Host,
    program: &str,
    key: Vec<u8>,
    at: String,
) -> Result<Writers, Error> {
    let asked = ownership::ask::Effective {
        program: program.to_owned(),
        key,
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

async fn file_writers(host: &Host, path: &str) -> Result<Writers, Error> {
    let guarded = host
        .query(files::ask::Guarded {
            path: path.to_owned(),
        })
        .await?;
    match guarded {
        Some(at) => owned_writers(host, files::PROGRAM, files::guard_key(&at), at).await,
        None => Ok(Writers::Anyone),
    }
}

#[derive(PartialEq)]
pub(crate) struct Detail {
    /// `None` once no script hands the account to harness
    pub setup: Option<AgentSetup>,
    pub ownership: Ownership,
    pub config_writers: Option<Writers>,
    pub conversation_writers: Option<Writers>,
    /// newest first, each with what its turns used
    pub threads: Vec<(ThreadRow, Usage)>,
    /// each conversation's topic, by its id, for those whose agent set one
    pub topics: HashMap<u64, String>,
    pub bound: Vec<u64>,
    pub tools: Vec<ToolInfo>,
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

    pub(crate) fn took(&mut self, page: PageResponse<Session>) {
        for session in page.items {
            let id = session.row.id;
            if let Some(topic) = session.topic {
                self.topics.insert(id, topic);
            }
            let model = ConversationModel {
                thread: id,
                kept: session.kept,
                window: session.window,
            };
            self.models.insert(id, model);
            let usage = session.tally.map(|tally| tally.usage);
            self.threads.push((session.row, usage.unwrap_or_default()));
        }
        self.next = page.next;
    }
}

fn status_of(closed: bool) -> SessionStatus {
    match closed {
        true => SessionStatus::Closed,
        false => SessionStatus::Live,
    }
}

pub(crate) async fn detail(
    host: Host,
    agent: u64,
    rooms: Rooms,
    shown: Shown,
) -> Result<Detail, Error> {
    let setup = setup(&host, agent);
    let ownership = host.query(identity::ask::Answers { account: agent });
    let sessions = host.query(harness::ask::Sessions {
        agent,
        status: Some(status_of(shown.closed)),
        page: PageRequest {
            after: None,
            limit: shown.asked,
        },
    });
    let bound = async {
        Ok::<_, Error>(
            host.query_all(|after| harness::ask::Bound {
                agent,
                page: page(after),
            })
            .await?
            .into_iter()
            .map(|thread| thread.id)
            .collect(),
        )
    };
    let failing = async {
        Ok::<_, Error>(
            final_errors(&host, agent)
                .await?
                .into_iter()
                .map(|error| (error.thread, error))
                .collect(),
        )
    };
    let tools = host.query(harness::ask::Tools);
    let (setup, ownership, sessions, bound, failing, tools) =
        futures::try_join!(setup, ownership, sessions, bound, failing, tools)?;
    let ownership = ownership.unwrap_or(Ownership::Anyone);
    let config_writers = async {
        Ok::<_, Error>(match &setup {
            Some(setup) if crate::words::runs_here(&setup.configured) => {
                Some(file_writers(&host, &setup.path).await?)
            }
            _ => None,
        })
    };
    let conversation_writers = async {
        Ok::<_, Error>(match &setup {
            Some(_) => {
                let key = harness::tables::CONVERSATIONS.key(&agent);
                let at = harness::conversation_key(agent);
                Some(owned_writers(&host, harness::PROGRAM, key, at).await?)
            }
            None => None,
        })
    };
    let current = async {
        Ok::<_, Error>(match setup.as_ref().and_then(|setup| setup.current) {
            Some(thread) => host.query(harness::ask::Thread { thread }).await?,
            None => None,
        })
    };
    let listen = setup.as_ref().and_then(|setup| setup.configured.config());
    let listen = listen.map_or(&[][..], |(_, config)| &config.listen[..]);
    let places = sessions
        .items
        .iter()
        .filter_map(|session| room_of(&session.row.place));
    let channels = places.chain(listen.iter().map(String::as_str));
    let names = name_rooms(&host, &rooms, channels.collect());
    let (config_writers, conversation_writers, current, _) =
        futures::try_join!(config_writers, conversation_writers, current, names)?;
    let mut detail = Detail {
        setup,
        ownership,
        config_writers,
        conversation_writers,
        threads: Vec::new(),
        topics: HashMap::new(),
        bound,
        tools,
        failing,
        models: HashMap::new(),
        agent,
        closed: shown.closed,
        next: None,
        current,
    };
    detail.took(sessions);
    Ok(detail)
}

pub(crate) async fn more(
    host: Host,
    agent: u64,
    closed: bool,
    after: Vec<u8>,
    rooms: Rooms,
) -> Result<PageResponse<Session>, Error> {
    let page = host
        .query(harness::ask::Sessions {
            agent,
            status: Some(status_of(closed)),
            page: PageRequest {
                after: Some(after),
                limit: None,
            },
        })
        .await?;
    let places = page
        .items
        .iter()
        .filter_map(|session| room_of(&session.row.place));
    name_rooms(&host, &rooms, places.collect()).await?;
    Ok(page)
}

async fn final_errors(host: &Host, agent: u64) -> Result<Vec<FinalError>, Error> {
    host.query_all(|after| harness::ask::FinalErrors {
        agent,
        page: page(after),
    })
    .await
}

async fn failing_of(host: &Host, thread: &ThreadRow) -> Result<Option<FinalError>, Error> {
    let errors = final_errors(host, thread.agent).await?;
    Ok(errors.into_iter().find(|error| error.thread == thread.id))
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
    pub fn reach(&self) -> Option<harness::Reached<'_>> {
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

    pub fn seen(&self) -> Option<harness::PieceAt> {
        let partial = self.partial.as_ref()?;
        let seq = partial.next_seq.checked_sub(1)?;
        Some(harness::PieceAt {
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
        let grown = harness::grown_partial(held, &drafted.head, &drafted.pieces);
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
    let asked = harness::ask::FramesFrom {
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
    let Some(thread) = host.query(harness::ask::Thread { thread: id }).await? else {
        return Ok(None);
    };
    let (first, _, held, withheld, drafted, topic, tally, setup, waits, armed, failing) = futures::try_join!(
        opened_at(&host, id),
        name_rooms(&host, &rooms, room_of(&thread.place).into_iter().collect()),
        host.query(harness::ask::Held { thread: id }),
        host.query(harness::ask::Withheld { thread: id }),
        partial_since(&host, id, None),
        topic(&host, id),
        tally(&host, id),
        card(&host, id),
        waits(&host, &thread),
        armed(&host, id),
        failing_of(&host, &thread),
    )?;
    let reply = drafted.as_ref().map_or(0, |drafted| drafted.reply);
    let partial =
        drafted.map(|drafted| harness::grown_partial(None, &drafted.head, &drafted.pieces));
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
    host.query_all(|after| harness::ask::Armed {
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
    seen: Option<harness::PieceAt>,
) -> Result<Delta, Error> {
    let thread = host.query(harness::ask::Thread { thread: id }).await?;
    // a wait starts or ends only with a write to the row or to a call: model's writes alone
    // move none
    let moved = touched.row || !touched.calls.is_empty();
    let waits = match (&thread, moved) {
        (Some(row), true) => Some(waits(&host, row).await?),
        _ => None,
    };
    let held = match touched.held {
        true => Some(host.query(harness::ask::Held { thread: id }).await?),
        false => None,
    };
    let withheld = match touched.withheld {
        true => Some(host.query(harness::ask::Withheld { thread: id }).await?),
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
    let failing = match (&thread, touched.failing) {
        (Some(row), true) => Some(failing_of(&host, row).await?),
        _ => None,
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
    let asked = harness::ask::FramesFrom {
        thread,
        from,
        page: span,
    };
    Ok(host.query(asked).await?.items)
}

// a provider's own models as harness last listed them; picking the provider asks harness to list
// them when it keeps none, and reading the screen only reads
#[derive(PartialEq)]
pub(crate) struct Offered {
    pub provider: String,
    pub models: Vec<ProviderModel>,
}

async fn kept_models(host: Host, provider: String) -> Result<Vec<ProviderModel>, Error> {
    host.query_all(|after| harness::ask::ProviderModels {
        provider: provider.clone(),
        page: page(after),
    })
    .await
}

pub(crate) async fn models(host: Host, provider: String) -> Result<Offered, Error> {
    let models = kept_models(host, provider.clone()).await?;
    Ok(Offered { provider, models })
}

pub(crate) async fn listed(host: Host, provider: String) -> Result<Offered, Error> {
    let offered = models(host.clone(), provider).await?;
    if !offered.models.is_empty() {
        return Ok(offered);
    }
    let list = harness::Op::ListModels {
        provider: offered.provider.clone(),
    };
    let asked = host.ask::<Submit<harness::Harness>>(list).await;
    if crate::applied(asked).is_err() {
        return Ok(offered);
    }
    models(host, offered.provider).await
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
    let object = match config_file(host, path, at).await.map_err(said)? {
        None if at.is_some() => config_file(host, path, None).await.map_err(said)?,
        object => object,
    };
    let Some(object) = object else {
        return Err(format!("No file is at {path}."));
    };
    let bytes = view::pictures::read_blob(host, &object)
        .await
        .map_err(said)?;
    let file: files::FileObj = abi::decode(&bytes).map_err(|refusal| refusal.sentence)?;
    let pieces =
        (file.pieces(0, file.size)).map_err(|index| format!("{path} lacks chunk {index}."))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    view::pictures::read_pieces(host, pieces)
        .await
        .map_err(said)
}

/// The thread at `place`: the open one, else the last one there.
pub(crate) async fn thread_at(host: Host, agent: u64, place: String) -> Result<Option<u64>, Error> {
    let asked = harness::ask::ThreadAt { agent, place };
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

// what `thread` waits on at model, read only while it waits: the calls named to every node that
// holds an account and the calls in the queue, harness's kept, another thread's reply left out
pub(crate) async fn waits(host: &Host, thread: &ThreadRow) -> Result<Vec<Wait>, Error> {
    let idle = thread.asking == Asking::Idle && thread.open_calls == 0;
    if thread.closed || idle {
        return Ok(Vec::new());
    }
    let mut nodes: Vec<Vec<u8>> = Vec::new();
    for held in held_accounts(host).await? {
        if !nodes.contains(&held.account.node) {
            nodes.push(held.account.node);
        }
    }
    let mut open = Vec::new();
    for node in nodes {
        let named = host
            .query_all(|after| model::ask::Calls {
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
        .query_all(|after| model::ask::Queued { page: page(after) })
        .await?;
    for row in queued {
        let place = (row.id, None, row.made);
        open.push((place, row.requester, row.ask, row.delivery));
    }
    let mut names = view::renamed::Names::default();
    let mut waits = Vec::new();
    for ((id, node, made), requester, ask, delivery) in open {
        if !names.same(host, &requester, harness::PROGRAM).await? {
            continue;
        }
        let Ok(ask) = abi::decode::<model::Ask>(&ask) else {
            continue;
        };
        let Some(on) = harness::awaited(&ask.head, &delivery) else {
            continue;
        };
        let theirs = match &on {
            Awaited::Reply { thread: asked } => *asked == thread.id,
            Awaited::Window { .. } | Awaited::Summary => true,
        };
        if theirs {
            waits.push(Wait { id, node, made, on });
        }
    }
    Ok(waits)
}

#[derive(PartialEq)]
pub(crate) struct Drafted {
    pub reply: u64,
    pub head: Partial,
    pub pieces: Vec<harness::Piece>,
}

async fn partial_since(
    host: &Host,
    thread: u64,
    seen: Option<harness::PieceAt>,
) -> Result<Option<Drafted>, Error> {
    let mut after = seen;
    loop {
        let mut pages: Vec<harness::PartialDelta> = Vec::new();
        let mut cursor = None;
        loop {
            let asked = harness::ask::PartialSince {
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
