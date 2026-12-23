//! Every read the screens make: the roster (harness's cards, the accounts, the rooms
//! its conversations sit in), one agent in full (who writes, topics, tallies, bound
//! conversations), one transcript as far as its list shows it, the models and services.
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::rc::Rc;

use access_contract::Writers;
use harness_contract::{
    AgentSetup, Asking, Awaited, BlobId, Body, Configured, ConversationModel, FinalError, Frame,
    Partial, Place, ProviderModel, SessionRow, SessionStatus, SessionsOf, Spoken, Tally, ThreadRow,
    ToolInfo, Usage, WaitFor, WaitRow, WaitsNotOver, WithheldFrame,
};
use identity_contract::{Ownership, PageRequest};
use policy_view::link;
use view::prelude::*;

use crate::places::Opening;
use crate::stats::Failing;

const SESSIONS: u64 = 20;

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
    pub people: HashSet<u64>,
    pub accounts: Vec<identity_contract::Account>,
    // the rooms the session has named, by channel id, which a thread's place holds
    pub rooms: Rooms,
    // the newest head's time, in milliseconds: now, as the chain tells it
    pub now: u64,
    pub model_ready: bool,
}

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

pub(crate) fn room_of(place: Place) -> Option<String> {
    match place {
        Place::Channel { channel } | Place::Thread { channel, .. } => Some(channel),
        Place::Resource { .. } | Place::Part { .. } => None,
    }
}

pub(crate) fn waited_at(event: &WaitFor) -> Option<Place> {
    match event {
        WaitFor::Message { channel, .. } => Place::at(channel, None).ok(),
        _ => None,
    }
}

// each room of `places` the session has not named yet, named in one read; a DM reads as the
// person it is with, so it needs no name
pub(crate) async fn name_rooms(
    host: &Host,
    rooms: &Rooms,
    places: impl IntoIterator<Item = Place>,
) -> Result<(), Error> {
    let ids: BTreeSet<String> = {
        let named = rooms.borrow();
        let unnamed = places
            .into_iter()
            .filter_map(room_of)
            .filter(|id| !chat_contract::is_direct(id) && !named.contains_key(id));
        unnamed.collect()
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

pub(crate) async fn roster(host: Host, rooms: Rooms, now: u64) -> Result<Roster, Error> {
    let accounts = host.query_all(|after| identity_contract::ask::List { page: page(after) });
    let agents = host.query_all(|after| harness_contract::ask::Agents { page: page(after) });
    let failing = crate::stats::failing_now(&host, &rooms);
    let (accounts, agents, failing) = futures::try_join!(accounts, agents, failing)?;
    let cards = agents.into_iter().map(|agent| {
        let account = accounts.iter().find(|account| account.number == agent);
        let failing = (failing.iter())
            .filter(|failing| failing.agent == agent)
            .cloned()
            .collect();
        drawn(&host, agent, account, failing)
    });
    let cards = futures::future::try_join_all(cards).await?;
    let agents: Vec<Card> = cards.into_iter().flatten().collect();
    let model_ready = !agents.is_empty() || model_ready(&host).await?;
    let spoken = agents
        .iter()
        .flat_map(|card| card.newest.iter().chain(&card.asking));
    let spoken = spoken.filter_map(|said| Place::of_key(&said.thread.place));
    let waited = agents
        .iter()
        .filter_map(|card| waited_at(&card.waits.newest.as_ref()?.event));
    name_rooms(&host, &rooms, spoken.chain(waited)).await?;
    Ok(Roster {
        agents,
        people: accounts
            .iter()
            .filter(|account| account.kind() == identity_contract::Kind::User)
            .map(|account| account.number)
            .collect(),
        names: accounts
            .iter()
            .map(|account| (account.number, account.card.name.clone()))
            .collect(),
        accounts,
        rooms,
        now,
        model_ready,
    })
}

async fn model_ready(host: &Host) -> Result<bool, Error> {
    let providers = providers(host.clone()).await?;
    Ok(providers.iter().any(|held| held.serving > 0))
}

async fn drawn(
    host: &Host,
    agent: u64,
    account: Option<&identity_contract::Account>,
    failing: Vec<Failing>,
) -> Result<Option<Card>, Error> {
    let (setup, doing, opened, waits) = futures::try_join!(
        host.query(harness_contract::ask::Card { agent }),
        host.query(harness_contract::ask::Conversing { agent }),
        host.query(harness_contract::ask::ConversationsOpened { agent }),
        host.query(harness_contract::ask::WaitsNotOver { agent }),
    )?;
    let Some(setup) = setup else {
        return Ok(None);
    };
    let serving = async {
        match &setup.configured {
            Configured::Provided { provider, .. } => served(host, provider).await.map(Some),
            _ => Ok(None),
        }
    };
    let newest = async {
        match doing.newest {
            Some(thread) => spoken(host, thread).await,
            None => Ok(None),
        }
    };
    let asking = doing.asking.iter().map(|thread| spoken(host, *thread));
    let asking = futures::future::try_join_all(asking);
    let (serving, newest, asking) = futures::try_join!(serving, newest, asking)?;
    Ok(Some(Card {
        name: account.map_or_else(
            || format!("account {agent}"),
            |account| account.card.name.clone(),
        ),
        note: account.and_then(|account| view::design::note(&account.kind())),
        open: doing.open,
        closed: opened.saturating_sub(doing.open),
        last_time: doing.last_time,
        newest,
        asking: asking.into_iter().flatten().collect(),
        failing,
        serving,
        waits,
        setup,
    }))
}

async fn session(host: &Host, thread: u64) -> Result<Option<SessionRow>, Error> {
    let named = harness_contract::ask::SessionRows {
        of: SessionsOf::Named {
            conversations: vec![thread],
        },
        page: PageRequest::first(1),
    };
    Ok(host.query(named).await?.items.into_iter().next())
}

async fn spoken(host: &Host, thread: u64) -> Result<Option<Spoken>, Error> {
    let row = session(host, thread).await?;
    Ok(row.map(|row| Spoken {
        thread: row.session.row,
        topic: row.session.topic,
    }))
}

async fn config_file(host: &Host, path: &str, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at,
    };
    let (_, entry) = match host.query(stat).await {
        Ok(stat) => stat,
        Err(refusal) => {
            let gone_at_the_snapshot =
                at.is_some() && refusal.code == files_contract::code::NOT_FOUND;
            if gone_at_the_snapshot {
                return Ok(None);
            }
            return Err(refusal);
        }
    };
    Ok(entry.and_then(|entry| match entry.node {
        files_contract::Node::File { file, .. } => Some(file),
        files_contract::Node::Dir { .. } | files_contract::Node::Symlink { .. } => None,
    }))
}

pub(crate) async fn held_accounts(host: &Host) -> Result<Vec<model_contract::Held>, Error> {
    let pool = |after| model_contract::ask::Accounts { page: page(after) };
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
    pub bound: HashSet<u64>,
    pub tools: Vec<ToolInfo>,
    pub failing: HashMap<u64, FinalError>,
    pub models: HashMap<u64, ConversationModel>,
    pub agent: u64,
    pub closed: bool,
    pub more: bool,
    /// where its current conversation's place opens
    pub opening: Option<Opening>,
}

/// Which of an agent's conversations its list shows: its open or its closed ones, and how many
/// times more of them were asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub agent: u64,
    pub reader: Option<u64>,
    pub closed: bool,
    pub grown: u64,
}

impl Shown {
    fn status(self) -> SessionStatus {
        match self.closed {
            true => SessionStatus::Closed,
            false => SessionStatus::Live,
        }
    }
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

    fn lists(&mut self, rows: Vec<SessionRow>) {
        for row in rows {
            let session = row.session;
            let id = session.row.id;
            if row.bound {
                self.bound.insert(id);
            }
            if let Some(error) = row.error {
                self.failing.insert(id, error);
            }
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
    }
}

async fn sessions(host: &Host, shown: Shown) -> Result<(Vec<SessionRow>, bool), Error> {
    let status = shown.status();
    let numbers = harness_contract::ask::SessionNumbers {
        agent: shown.agent,
        status,
        page: PageRequest::first(SESSIONS * (shown.grown + 1)),
    };
    let numbers = host.query(numbers).await?;
    let rows = numbers.items.iter().map(|thread| session(host, *thread));
    let rows = futures::future::try_join_all(rows).await?;
    let listed = (rows.into_iter().flatten()).filter(|row| status.admits(&row.session.row));
    Ok((listed.collect(), numbers.next.is_some()))
}

pub(crate) async fn detail(
    host: Host,
    agent: u64,
    reader: Option<u64>,
    rooms: Rooms,
    shown: Shown,
) -> Result<Detail, Error> {
    let setup = setup(&host, agent);
    let ownership = host.query(identity_contract::ask::Answers { account: agent });
    let tools = host.query(harness_contract::ask::Tools);
    let (setup, ownership, (rows, more), tools) =
        futures::try_join!(setup, ownership, sessions(&host, shown), tools)?;
    let ownership = ownership.unwrap_or(Ownership::Anyone);
    let config_writers = async {
        Ok::<_, Error>(match &setup {
            Some(setup) if crate::words::runs_here(&setup.configured) => {
                Some(file_writers(&host, &setup.path).await?)
            }
            _ => None,
        })
    };
    let may_start = async {
        match reader.filter(|_| setup.is_some()) {
            Some(account) => {
                host.query(harness_contract::ask::MayStart { agent, account })
                    .await
            }
            None => Ok(false),
        }
    };
    let opening = async {
        let current = match setup.as_ref().and_then(|setup| setup.current) {
            Some(thread) => host.query(harness_contract::ask::Thread { thread }).await?,
            None => None,
        };
        Ok::<_, Error>(match current {
            Some(thread) => Opening::of_thread(&host, &thread).await,
            None => None,
        })
    };
    let listen = setup.as_ref().and_then(|setup| setup.configured.config());
    let listen = listen.map_or(&[][..], |(_, config)| &config.listen[..]);
    let places = rows
        .iter()
        .filter_map(|row| Place::of_key(&row.session.row.place));
    let listened = listen.iter().map(|id| Place::Channel {
        channel: id.clone(),
    });
    let names = name_rooms(&host, &rooms, places.chain(listened));
    let (config_writers, may_start, opening, _) =
        futures::try_join!(config_writers, may_start, opening, names)?;
    let mut detail = Detail {
        setup,
        ownership,
        config_writers,
        may_start,
        threads: Vec::new(),
        topics: HashMap::new(),
        bound: HashSet::new(),
        tools,
        failing: HashMap::new(),
        models: HashMap::new(),
        agent,
        closed: shown.closed,
        more,
        opening,
    };
    detail.lists(rows);
    Ok(detail)
}

async fn final_errors(host: &Host, agent: u64) -> Result<Vec<FinalError>, Error> {
    host.query_all(|after| harness_contract::ask::FinalErrors {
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
    /// Whether the reply forming was read since this opened: what it held then was not written now.
    pub is_followed: bool,
    pub topic: Option<String>,
    pub tally: Tally,
    pub waits: Option<Vec<Wait>>,
    // the window its general input waits out before a turn, while one is open
    // what its agent waits for (`wait_for`), each until it is over
    pub armed: Vec<WaitRow>,
    pub opening: Option<Opening>,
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

    pub fn of(parts: Parts) -> Transcript {
        Transcript {
            frames: Vec::new(),
            from: parts.thread.frames + 1,
            thread: parts.thread,
            first: parts.first,
            held: parts.held,
            withheld: parts.withheld,
            setup: parts.setup,
            partial: None,
            reply: 0,
            is_followed: false,
            topic: parts.topic,
            tally: parts.tally,
            waits: None,
            armed: parts.armed,
            opening: parts.opening,
            failing: parts.failing,
        }
    }

    pub fn moved(&mut self, parts: Parts) {
        if self.thread.asking != parts.thread.asking {
            self.waits = None;
        }
        self.thread = parts.thread;
        self.first = parts.first.or(self.first);
        self.held = parts.held;
        self.withheld = parts.withheld;
        self.setup = parts.setup;
        self.topic = parts.topic;
        self.tally = parts.tally;
        self.armed = parts.armed;
        self.opening = parts.opening;
        self.failing = parts.failing;
    }

    pub fn seen(&self) -> Option<harness_contract::PieceAt> {
        let partial = self.partial.as_ref()?;
        let seq = partial.next_seq.checked_sub(1)?;
        Some(harness_contract::PieceAt {
            reply: self.reply,
            seq,
        })
    }

    pub fn drafted(&mut self, drafted: Option<Drafted>) {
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

#[derive(Clone, PartialEq)]
pub(crate) struct Parts {
    pub thread: ThreadRow,
    pub opening: Option<Opening>,
    pub first: Option<u64>,
    pub held: Vec<Body>,
    pub withheld: Vec<WithheldFrame>,
    pub setup: Option<AgentSetup>,
    pub topic: Option<String>,
    pub tally: Tally,
    pub armed: Vec<WaitRow>,
    pub failing: Option<FinalError>,
}

pub(crate) async fn parts(
    host: Host,
    once: Host,
    id: u64,
    rooms: Rooms,
) -> Result<Option<Parts>, Error> {
    let Some(thread) = host
        .query(harness_contract::ask::Thread { thread: id })
        .await?
    else {
        return Ok(None);
    };
    let (first, _, held, withheld, topic, tally, setup, armed, failing) = futures::try_join!(
        opened_at(&once, id),
        name_rooms(&host, &rooms, Place::of_key(&thread.place)),
        host.query(harness_contract::ask::Held { thread: id }),
        host.query(harness_contract::ask::Withheld { thread: id }),
        topic(&host, id),
        tally(&host, id),
        card(&host, id),
        armed(&host, id),
        failing_of(&host, &thread),
    )?;
    let waited = armed.iter().filter_map(|row| waited_at(&row.event));
    let named = name_rooms(&host, &rooms, waited);
    let (named, opening) = futures::join!(named, Opening::of_thread(&host, &thread));
    named?;
    Ok(Some(Parts {
        thread,
        opening,
        first,
        held,
        withheld,
        setup,
        topic,
        tally,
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
    let object = match config_file(host, path, at).await.map_err(said)? {
        None if at.is_some() => config_file(host, path, None).await.map_err(said)?,
        object => object,
    };
    let Some(object) = object else {
        return Err(format!("No file is at {path}."));
    };
    file_reads::bytes(host, &object).await.map_err(said)
}

/// The thread at `place`: the open one, else the last one there.
pub(crate) async fn thread_at(host: Host, agent: u64, place: String) -> Result<Option<u64>, Error> {
    let asked = harness_contract::ask::ThreadAt { agent, place };
    Ok(host.query(asked).await?.map(|thread| thread.id))
}

// one of harness's model calls still open: what it waits for, at which node or in the queue, since when
#[derive(Clone, PartialEq)]
pub(crate) struct Wait {
    pub id: u64,
    pub node: Option<Vec<u8>>,
    pub made: u64,
    pub on: Awaited,
}

pub(crate) async fn waits(host: Host, thread: ThreadRow) -> Result<Vec<Wait>, Error> {
    let idle = thread.asking == Asking::Idle && thread.open_calls == 0;
    let waits_on_none = thread.closed || idle;
    if waits_on_none {
        return Ok(Vec::new());
    }
    let mut nodes: Vec<Vec<u8>> = Vec::new();
    for held in held_accounts(&host).await? {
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
            .same(&host, &requester, harness_contract::PROGRAM)
            .await?
        {
            continue;
        }
        let Ok(ask) = abi::decode::<model_contract::Ask>(&ask) else {
            continue;
        };
        let Some(on) = harness_contract::awaited(&ask.head, &delivery) else {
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

#[derive(Clone, PartialEq)]
pub(crate) struct Drafted {
    pub reply: u64,
    pub head: Partial,
    pub pieces: Vec<harness_contract::Piece>,
}

impl Drafted {
    pub fn is_written(&self) -> bool {
        let is_the_answer = |piece: &harness_contract::Piece| {
            let block = usize::try_from(piece.block).ok();
            let said = block.and_then(|block| self.head.said.get(block));
            matches!(
                said,
                Some(harness_contract::Said::Text(_) | harness_contract::Said::Cited { .. })
            )
        };
        self.pieces.iter().any(is_the_answer)
    }
}

pub(crate) async fn partial_since(
    host: Host,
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
