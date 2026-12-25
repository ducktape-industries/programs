//! Every read the screens make: the roster (harness's cards, each agent's name, the rooms
//! its conversations sit in), one agent in full (who writes, topics, tallies, bound
//! conversations), one transcript as far as its list shows it, the models and services.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::rc::Rc;

use abi::open::Open;
use harness_contract::{
    AgentNow, AgentSetup, Asking, BlobId, Body, Configured, ConversationModel, FinalError, Frame,
    ListedSetup, Partial, Place, ProviderModel, SessionRow, SessionStatus, SessionsOf, Spoken,
    Tally, ThreadRow, ToolInfo, UnderWay, UnderWayOf, Usage, WithheldFrame,
};
use identity_contract::{Ownership, PageRequest};
use ownership_contract::{Party, Writers};
use view::accounts::{Names, Principal};
use view::design::wanted::Wanted;
use view::host::Page;
use view::prelude::*;

use crate::places::Opening;
use crate::roll::Whom;
use crate::stats::Failing;
use crate::words::draws_alike;

const SESSIONS: u64 = 20;

pub(crate) fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

/// The agents a screen rests on, what each is called and how it is set up, and whose model asks go
/// unanswered: read at once for all of them.
#[derive(Clone, PartialEq)]
pub(crate) struct Index {
    pub agents: Vec<Seated>,
    pub failing: Vec<Failing>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct Seated {
    pub agent: u64,
    pub name: String,
    pub note: Option<&'static str>,
    pub setup: ListedSetup,
}

impl Seated {
    /// The provider it asks, where harness runs it with one.
    pub fn asks(&self) -> Option<&str> {
        match &self.setup.configured {
            Configured::Provided { provider, .. } => Some(provider),
            _ => None,
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct Roster {
    agents: Vec<Rc<Card>>,
    pub groups: Groups,
    reader: Option<u64>,
    pub model_ready: bool,
}

/// The agents as the list parts them, each in the order it lists them.
#[derive(Default, PartialEq)]
pub(crate) struct Groups {
    pub mine: Vec<Rc<Card>>,
    pub others: Vec<Rc<Card>>,
    pub revoked: Vec<Rc<Card>>,
}

impl Groups {
    fn of(agents: &[Rc<Card>], reader: Option<u64>) -> Groups {
        let mut groups = Groups::default();
        for card in agents {
            let is_revoked = card.setup.standing == identity_contract::Standing::Revoked;
            let is_mine = Some(card.setup.manager) == reader;
            let group = match (is_revoked, is_mine) {
                (true, _) => &mut groups.revoked,
                (false, true) => &mut groups.mine,
                (false, false) => &mut groups.others,
            };
            group.push(card.clone());
        }
        groups
    }
}

/// One agent, by all that is read of it.
#[derive(Clone, PartialEq)]
pub(crate) struct Card {
    pub name: String,
    pub setup: ListedSetup,
    // when one of its conversations last moved, once it has one
    pub last_time: Option<u64>,
    pub newest: Option<Spoken>,
    // each open conversation asking, newest first
    pub asking: Vec<Spoken>,
    pub failing: Vec<Failing>,
    pub serving: Option<usize>,
    pub under_way: UnderWayOf,
    // "suspended" or "revoked", for an agent that is
    pub note: Option<&'static str>,
}

impl Roster {
    pub fn of(agents: Vec<Rc<Card>>, reader: Option<u64>, model_ready: bool) -> Roster {
        Roster {
            groups: Groups::of(&agents, reader),
            agents,
            reader,
            model_ready,
        }
    }

    /// Holds `card` in the place of the one it lists of that agent, and says whether that agent is
    /// drawn otherwise by it: `None` where it lists none.
    pub fn takes(&mut self, card: Rc<Card>, now: u64) -> Option<bool> {
        let agent = card.setup.agent;
        let mut agents = self.agents.iter_mut();
        let held = agents.find(|held| held.setup.agent == agent)?;
        let is_drawn_otherwise = !draws_alike(held, &card, now);
        *held = card;
        self.groups = Groups::of(&self.agents, self.reader);
        Some(is_drawn_otherwise)
    }

    pub fn read_by(&mut self, reader: Option<u64>) {
        self.reader = reader;
        self.groups = Groups::of(&self.agents, reader);
    }

    pub fn is_empty(&self) -> bool {
        self.agents.is_empty()
    }

    pub fn cards(&self) -> impl Iterator<Item = &Card> {
        self.agents.iter().map(Rc::as_ref)
    }

    pub fn card(&self, agent: u64) -> Option<&Card> {
        self.cards().find(|card| card.setup.agent == agent)
    }
}

pub(crate) async fn setup(host: &Host, agent: u64) -> Result<Option<AgentSetup>, Error> {
    host.query(harness_contract::ask::Agent { agent }).await
}

// what a list or a conversation shows of an agent: its setup without its system prompt, which
// only the agent's own screen reads (`setup`)
async fn setup_of(host: &Host, thread: u64) -> Result<Option<AgentSetup>, Error> {
    host.query(harness_contract::ask::ThreadCard { thread })
        .await
}

pub(crate) type RoomNames = BTreeMap<String, String>;

/// The names every read of chat came upon: `Agents::hear_rooms` alone hears them, whichever read
/// it was and whether or not the rest of its answer moved.
pub(crate) type Rooms = Wanted<RoomNames>;

fn say_rooms(rooms: &Rooms, names: RoomNames) {
    rooms.note(|said| {
        said.extend(names);
        true
    });
}

pub(crate) fn room_of(place: Place) -> Option<String> {
    match place {
        Place::Channel { channel } | Place::Thread { channel, .. } => Some(channel),
        Place::Resource { .. } | Place::Part { .. } => None,
    }
}

pub(crate) async fn name_rooms(
    host: &Host,
    rooms: &Rooms,
    places: impl IntoIterator<Item = Place>,
) -> Result<RoomNames, Error> {
    let shared = |id: &String| !chat_contract::is_direct(id);
    let ids: BTreeSet<String> = (places.into_iter())
        .filter_map(room_of)
        .filter(shared)
        .collect();
    if ids.is_empty() {
        return Ok(RoomNames::new());
    }
    let asked = chat_contract::ask::Names {
        ids: ids.into_iter().collect(),
    };
    let names: RoomNames = host.query(asked).await?.into_iter().collect();
    say_rooms(rooms, names.clone());
    Ok(names)
}

pub(crate) async fn rooms_named(
    host: Host,
    rooms: Rooms,
    starts: String,
    after: Option<Vec<u8>>,
) -> Result<Page<chat_contract::RoomName>, Error> {
    let page = PageRequest { after, limit: None };
    let found = host
        .query(chat_contract::ask::RoomsNamed { starts, page })
        .await?;
    let named = found.items.iter();
    let named = named.map(|room| (room.id.clone(), room.name.clone()));
    say_rooms(&rooms, named.collect());
    Ok((found.items, found.next))
}

async fn setups(host: &Host, whom: Whom) -> Result<Vec<ListedSetup>, Error> {
    let agent = match whom {
        Whom::Every => {
            let every = |after| harness_contract::ask::Setups { page: page(after) };
            let setups = host.query_all(every).await?;
            return Ok(setups.iter().filter_map(Open::read).collect());
        }
        Whom::One(one) => one,
    };
    let Some(agent) = agent else {
        return Ok(Vec::new());
    };
    let setup = host.query(harness_contract::ask::Card { agent }).await?;
    Ok(setup.map(ListedSetup::from).into_iter().collect())
}

pub(crate) async fn index(host: Host, rooms: Rooms, whom: Whom) -> Result<Index, Error> {
    let (setups, failing) =
        futures::try_join!(setups(&host, whom), crate::stats::failing_now(&host))?;
    let failing = failing.into_iter();
    let failing: Vec<Failing> = failing
        .filter(|failing| whom.holds(failing.agent))
        .collect();
    let agents = setups.iter().map(|setup| setup.agent);
    let names = view::accounts::named(&host, agents).await?;
    name_rooms(&host, &rooms, failing.iter().filter_map(Failing::place)).await?;
    let agents = setups.into_iter().map(|setup| {
        let account = Principal::Account(setup.agent);
        Seated {
            agent: setup.agent,
            name: names.member(&account),
            note: names.kind(&account).and_then(design::note),
            setup,
        }
    });
    Ok(Index {
        agents: agents.collect(),
        failing,
    })
}

pub(crate) async fn model_ready(host: Host) -> Result<bool, Error> {
    let providers = providers(host).await?;
    Ok(providers.iter().any(|held| held.serving > 0))
}

pub(crate) async fn doing(host: Host, rooms: Rooms, agent: u64) -> Result<AgentNow, Error> {
    let now = host
        .query(harness_contract::ask::AgentNow { agent })
        .await?;
    let now = now.read().ok_or_else(|| {
        view::host::malformed(format!("what agent {agent} does now does not read"))
    })?;
    let spoken = now.newest.iter().chain(&now.asking);
    let spoken = spoken.filter_map(|said| Place::of_key(&said.thread.place));
    name_rooms(&host, &rooms, spoken).await?;
    Ok(now)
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

async fn config_file(host: &Host, path: &str, at: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    Ok(stood(host, path, at).await?.1)
}

/// The snapshot read, the newest where `at` names none, and the file `path` held there.
async fn stood(
    host: &Host,
    path: &str,
    at: Option<BlobId>,
) -> Result<(Option<BlobId>, Option<BlobId>), Error> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at,
    };
    let (snapshot, entry) = match host.query(stat).await {
        Ok(stat) => stat,
        Err(refusal) => {
            let gone_at_the_snapshot =
                at.is_some() && refusal.code == files_contract::code::NOT_FOUND;
            if gone_at_the_snapshot {
                return Ok((at, None));
            }
            return Err(refusal);
        }
    };
    let file = entry.and_then(|entry| match entry.node {
        files_contract::Node::File { file, .. } => Some(file),
        files_contract::Node::Dir { .. } | files_contract::Node::Symlink { .. } => None,
    });
    Ok((snapshot, file))
}

pub(crate) async fn held_accounts(host: &Host) -> Result<Vec<model_contract::Held>, Error> {
    let pool = |after| model_contract::ask::Accounts { page: page(after) };
    none_without_model(host.query_all(pool).await)
}

/// A network that runs no model holds no account of any provider.
fn none_without_model<T: Default>(read: Result<T, Error>) -> Result<T, Error> {
    match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Ok(T::default()),
        read => read,
    }
}

/// How many of `provider`'s accounts model holds ready on a node it is placed on.
pub(crate) async fn served(host: Host, provider: String) -> Result<usize, Error> {
    let asked = model_contract::ask::Ready { provider };
    Ok(none_without_model(host.query(asked).await)? as usize)
}

/// The line `thread`'s agent last set with `thread_topic`, if it set one.
async fn topic(host: &Host, thread: u64) -> Result<Option<String>, Error> {
    host.query(harness_contract::ask::Topic { thread }).await
}

// what `thread`'s turns used and how often it was summarized, as harness keeps it
async fn tally(host: &Host, thread: u64) -> Result<Tally, Error> {
    host.query(harness_contract::ask::Tally { thread }).await
}

/// Who may change a file: anyone where no guard covers it, else the owner of the policy that guards
/// `at`, the file or a folder above it, and whoever that policy lets write.
#[derive(PartialEq)]
pub(crate) enum Changing {
    Anyone,
    Guarded {
        at: String,
        owner: Party,
        write: Writers,
    },
}

async fn file_writers(host: &Host, path: &str) -> Result<Changing, Error> {
    let guarded = host
        .query(files_contract::ask::Guarded {
            path: path.to_owned(),
        })
        .await?;
    let Some(at) = guarded else {
        return Ok(Changing::Anyone);
    };
    let asked = ownership_contract::ask::Effective {
        program: files_contract::PROGRAM.to_owned(),
        key: files_contract::guard_key(&at),
    };
    Ok(match host.query(asked).await? {
        Some(policy) => Changing::Guarded {
            at,
            owner: policy.owner,
            write: policy.write,
        },
        None => Changing::Anyone,
    })
}

#[derive(PartialEq)]
pub(crate) struct Detail {
    /// `None` once no script hands the account to harness
    pub setup: Option<AgentSetup>,
    pub ownership: Ownership,
    pub config_writers: Option<Changing>,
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

pub(crate) async fn detail(host: Host, rooms: Rooms, shown: Shown) -> Result<Detail, Error> {
    let Shown { agent, reader, .. } = shown;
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

#[derive(PartialEq)]
pub(crate) struct Transcript {
    pub thread: ThreadRow,
    pub frames: Vec<Rc<Frame>>,
    pub from: u64,
    // when the conversation's first frame was written: when it opened
    pub first: Option<u64>,
    pub held: Vec<Body>,
    /// the frames left out of the model's view, which it reads in parts
    pub withheld: Vec<WithheldFrame>,
    pub setup: Option<AgentSetup>,
    pub topic: Option<String>,
    pub tally: Tally,
    pub waits: Option<Vec<Wait>>,
    pub under_way: Vec<UnderWay>,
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

    pub fn frame(&self, seq: u64) -> Option<&Rc<Frame>> {
        let at = seq.checked_sub(self.from)?;
        self.frames.get(at as usize)
    }

    pub fn joined(&mut self, read: Vec<Frame>) {
        let mut read: Vec<Rc<Frame>> = read.into_iter().map(Rc::new).collect();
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
            topic: parts.topic,
            tally: parts.tally,
            waits: None,
            under_way: parts.under_way,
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
        self.under_way = parts.under_way;
        self.opening = parts.opening;
        self.failing = parts.failing;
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
    pub under_way: Vec<UnderWay>,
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
    let (first, _, held, withheld, topic, tally, setup, under_way, failing) = futures::try_join!(
        opened_at(&once, id),
        name_rooms(&host, &rooms, Place::of_key(&thread.place)),
        held(&host, id),
        withheld(&host, id),
        topic(&host, id),
        tally(&host, id),
        setup_of(&host, id),
        under_way(&host, id),
        host.query(harness_contract::ask::FinalError { thread: id }),
    )?;
    let opening = Opening::of_thread(&host, &thread).await;
    Ok(Some(Parts {
        thread,
        opening,
        first,
        held,
        withheld,
        setup,
        topic,
        tally,
        under_way,
        failing,
    }))
}

async fn held(host: &Host, thread: u64) -> Result<Vec<Body>, Error> {
    let asked = harness_contract::ask::HeldInputs {
        thread,
        page: PageRequest::default(),
    };
    Ok(host.query(asked).await?.items)
}

async fn withheld(host: &Host, thread: u64) -> Result<Vec<WithheldFrame>, Error> {
    host.query_all(|after| harness_contract::ask::WithheldFrames {
        thread,
        page: page(after),
    })
    .await
}

async fn under_way(host: &Host, thread: u64) -> Result<Vec<UnderWay>, Error> {
    host.query_all(|after| harness_contract::ask::UnderWay {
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
        provided.serving = served(host.clone(), provided.provider.clone()).await?;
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

/// The bytes `path` holds now, and the snapshot they were read at, which a commit over them names.
pub(crate) async fn file_now(
    host: &Host,
    path: &str,
) -> Result<(Vec<u8>, Option<[u8; 32]>), String> {
    let said = |refusal: Error| design::sentence(&refusal);
    let (snapshot, object) = stood(host, path, None).await.map_err(said)?;
    let Some(object) = object else {
        return Err(format!("No file is at {path}."));
    };
    let bytes = file_reads::bytes(host, &object).await.map_err(said)?;
    let read_at = match snapshot {
        Some(BlobId::Sha256(digest)) => Some(digest),
        Some(BlobId::Sha1(_)) | None => None,
    };
    Ok((bytes, read_at))
}

pub(crate) async fn called_at(
    host: Host,
    rooms: Rooms,
    agent: u64,
    place: &str,
) -> Result<(Names, RoomNames), Error> {
    let place = Place::of_key(place);
    let channel = place.clone().and_then(room_of);
    let peers = channel.as_deref().and_then(chat_contract::dm_peers);
    let peers = peers.into_iter().flat_map(|(a, b)| [a, b]);
    let names = view::accounts::named(&host, peers.chain([agent]));
    let rooms = name_rooms(&host, &rooms, place);
    futures::try_join!(names, rooms)
}

/// The thread at `place`: the open one, else the last one there.
pub(crate) async fn thread_at(host: Host, agent: u64, place: String) -> Result<Option<u64>, Error> {
    let asked = harness_contract::ask::ThreadAt { agent, place };
    Ok(host.query(asked).await?.map(|thread| thread.id))
}

#[derive(Clone, PartialEq)]
pub(crate) struct Wait {
    pub id: u64,
    pub node: Option<Vec<u8>>,
    pub made: u64,
}

pub(crate) async fn waits(host: Host, thread: ThreadRow) -> Result<Vec<Wait>, Error> {
    let idle = thread.asking == Asking::Idle && thread.open_calls == 0;
    let waits_on_none = thread.closed || idle;
    if waits_on_none {
        return Ok(Vec::new());
    }
    let mut names = view::renamed::Names::default();
    let now = names.now(&host, harness_contract::PROGRAM).await?;
    let harness = now.unwrap_or_else(|| harness_contract::PROGRAM.to_owned());
    let [replies, summaries] = harness_contract::deliveries(thread.id);
    let asked = [replies, summaries, harness_contract::metadata_as(thread.id)];
    let asked = asked.map(|delivery| open_calls(&host, &harness, delivery));
    let open = futures::future::try_join_all(asked).await?;
    let wait = |call: model_contract::OpenCall| Wait {
        id: call.id,
        node: call.node,
        made: call.since,
    };
    Ok(open.into_iter().flatten().map(wait).collect())
}

async fn open_calls(
    host: &Host,
    requester: &str,
    delivery: model_contract::Delivery,
) -> Result<Vec<model_contract::OpenCall>, Error> {
    let read = host.query_all(|after| model_contract::ask::DeliveringCalls {
        requester: requester.to_owned(),
        delivery: delivery.clone(),
        page: page(after),
    });
    none_without_model(read.await)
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
