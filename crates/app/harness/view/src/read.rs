//! Every read the screens make: the roster (harness's cards, each agent's name, the rooms
//! its conversations sit in), one agent in full (who writes, its conversations and their
//! topics), what stands of one conversation beside its record, the models and services.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use abi::open::Open;
use agents_trait::Turn;
use harness_contract::{
    AgentNow, AgentSetup, Body, FinalError, Frame, ListedSetup, Partial, Place, ProviderModel,
    Serving, ServingOf, SessionRow, SessionStatus, SessionsOf, Spoken, Tally, ThreadRow, ToolOf,
    TurnNow, UnderWay, UnderWayOf, WithheldFrame, WorkNow,
};
use harness_provider_trait::{Plan, Provider};
use identity_role::{Known, Ownership, PageRequest, Reference};
use model_wire::naming::Naming;
use ownership_role::{Party, Writers};
use resource_trait::Address;
use view::accounts::Names;
use view::design::wanted::Wanted;
use view::host::{self, Page};
use view::methods::Call;
use view::prelude::*;
use view::renamed;
use working_view::Doing;

use crate::places::Opening;
use crate::roll::Whom;
use crate::stats::Failing;
use crate::words::{draws_alike, runs_here};

const SESSIONS: u64 = 20;

pub(crate) fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

pub(crate) fn names_a_provider(setup: &ListedSetup) -> bool {
    setup.configured.reached().is_some()
}

#[derive(PartialEq)]
pub(crate) struct Roster {
    agents: Vec<Rc<Card>>,
    positions: BTreeMap<u64, usize>,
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
            let is_revoked = card.setup.standing == identity_role::Standing::Revoked;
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
    pub at_work: Vec<Working>,
    pub failing: Vec<Failing>,
    /// Whether it would be answered if it were asked something new.
    pub serving: Option<Serving>,
    /// The same of its conversations asked on: of each that stopped, and, where nobody takes a new one, of
    /// those at work.
    pub serving_in: BTreeMap<u64, Serving>,
    pub under_way: UnderWayOf,
}

/// A conversation at work, as harness says who is, and where its row asks no model what its turn does,
/// once that is read.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Working {
    pub now: WorkNow,
    pub does: Option<Doing>,
}

impl Roster {
    pub fn of(agents: Vec<Rc<Card>>, reader: Option<u64>, model_ready: bool) -> Roster {
        Roster {
            positions: agents
                .iter()
                .enumerate()
                .map(|(index, card)| (card.setup.agent, index))
                .collect(),
            groups: Groups::of(&agents, reader),
            agents,
            reader,
            model_ready,
        }
    }

    /// Holds `card` in the place of the one it lists of that agent, and says whether that agent is
    /// drawn otherwise by it: `None` where it lists none.
    pub fn takes(&mut self, card: Rc<Card>) -> Option<bool> {
        let agent = card.setup.agent;
        let held = &mut self.agents[*self.positions.get(&agent)?];
        let is_drawn_otherwise = !draws_alike(held, &card);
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
        Some(&self.agents[*self.positions.get(&agent)?])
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

/// The names every read of a room came upon: `Agents::hear_rooms` alone hears them, whichever read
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

async fn room_called(
    host: &Host,
    rooms: &str,
    id: String,
) -> Result<Option<(String, String)>, Error> {
    let at = Address::of(rooms_trait::room(rooms, &id));
    let label = view::talk::label(host, &at).await?;
    Ok(label.map(|label| (id, label.title)))
}

pub(crate) async fn name_rooms(
    host: &Host,
    rooms: &Rooms,
    places: impl IntoIterator<Item = Place>,
) -> Result<RoomNames, Error> {
    let shared = |id: &String| !rooms_trait::direct::is_direct(id);
    let ids: BTreeSet<String> = (places.into_iter())
        .filter_map(room_of)
        .filter(shared)
        .collect();
    let Some(keeper) = host.seated(rooms_trait::NAME).await? else {
        return Ok(RoomNames::new());
    };
    let called = ids.into_iter().map(|id| room_called(host, &keeper, id));
    let called = futures::future::try_join_all(called).await?;
    let names: RoomNames = called.into_iter().flatten().collect();
    say_rooms(rooms, names.clone());
    Ok(names)
}

pub(crate) async fn rooms_named(
    host: Host,
    rooms: Rooms,
    starts: String,
    after: Option<Vec<u8>>,
) -> Result<Page<rooms_trait::RoomName>, Error> {
    let page = PageRequest { after, limit: None };
    let found = host
        .query(rooms_trait::ask::Named {
            starts,
            by: rooms_trait::By::Name,
            page,
        })
        .await?;
    let named = found.items.iter();
    let named = named.map(|room| (room.id.clone(), room.name.clone()));
    say_rooms(&rooms, named.collect());
    Ok((found.items, found.next))
}

async fn elsewhere(
    host: &Host,
    names: &mut renamed::Names,
    known: &Known,
    reader: Option<u64>,
) -> Result<bool, Error> {
    let Some(identity_role::Kind::Program {
        manager,
        category: identity_role::Category::Agent,
        script,
        ..
    }) = known.kind()
    else {
        return Ok(false);
    };
    let active = Some(manager) == reader && !known.revoked();
    if !active {
        return Ok(false);
    }
    let Some(script) = script else {
        return Ok(true);
    };
    Ok(!names
        .same(host, &script.calls, harness_contract::PROGRAM)
        .await?)
}

pub(crate) async fn external(host: Host, reader: u64) -> Result<Vec<Known>, Error> {
    let mut names = renamed::Names::default();
    let mut agents = Vec::new();
    let accounts = host
        .query_all(|page| identity_role::ask::Find {
            which: identity_role::Which::ManagedBy(reader),
            page,
        })
        .await?;
    for known in accounts.iter().filter_map(Open::read) {
        if elsewhere(&host, &mut names, &known, Some(reader)).await? {
            agents.push(known);
        }
    }
    Ok(agents)
}

/// How each agent a screen rests on is set up.
pub(crate) async fn setups(host: Host, whom: Whom) -> Result<Vec<ListedSetup>, Error> {
    let agent = match whom {
        Whom::Every => {
            let setups = host.query_all(|page| harness_contract::ask::Setups { page });
            let setups = setups.await?;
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

/// What each of these agents is called.
pub(crate) async fn called(
    host: Host,
    agents: BTreeSet<u64>,
) -> Result<BTreeMap<u64, String>, Error> {
    let names = view::accounts::named(&host, agents.iter().copied()).await?;
    let agents = agents.into_iter();
    let called = agents.map(|agent| (agent, crate::words::name_alone(&names, agent)));
    Ok(called.collect())
}

/// Whose model asks go unanswered, of the agents a screen rests on.
pub(crate) async fn failing(host: Host, rooms: Rooms, whom: Whom) -> Result<Vec<Failing>, Error> {
    let failing = crate::stats::failing_now(&host).await?.into_iter();
    let failing: Vec<Failing> = failing
        .filter(|failing| whom.holds(failing.agent))
        .collect();
    name_rooms(&host, &rooms, failing.iter().filter_map(Failing::place)).await?;
    Ok(failing)
}

pub(crate) async fn model_ready(host: Host) -> Result<bool, Error> {
    let providers = providers(host).await?;
    Ok(providers.iter().any(|held| held.serving > 0))
}

pub(crate) async fn doing(host: Host, rooms: Rooms, agent: u64) -> Result<AgentNow, Error> {
    let now = host
        .query(harness_contract::ask::AgentNow { agent })
        .await?;
    let now = now
        .read()
        .ok_or_else(|| view::host::malformed(say!(what_agent_agent_does_now, agent)))?;
    let spoken = now.newest.iter().chain(&now.asking);
    let spoken = spoken.filter_map(|said| Place::of_key(&said.thread.place));
    name_rooms(&host, &rooms, spoken).await?;
    Ok(now)
}

/// The same session facts the view of the thing being worked on reads.
pub(crate) async fn open_sessions(
    host: &Host,
    conversations: &[u64],
) -> Result<BTreeMap<u64, agents_trait::Work>, Error> {
    let rows = host
        .query_all(|page| agents_trait::ask::At {
            which: agents_trait::Which::These(conversations.to_vec()),
            page,
        })
        .await?;
    let open = rows.iter().filter_map(Open::read);
    Ok(open.map(|row| (row.conversation, row)).collect())
}

pub(crate) async fn everyone_at_work(host: Host) -> Result<Vec<WorkNow>, Error> {
    let rows = host.query_all(|page| harness_contract::ask::AtWork { page });
    Ok(rows.await?.iter().filter_map(Open::read).collect())
}

pub(crate) async fn turns(
    host: Host,
    rooms: Rooms,
    works: Vec<WorkNow>,
) -> Result<BTreeMap<u64, Doing>, Error> {
    let conversations = works.iter().map(|one| one.conversation).collect();
    let turns = harness_contract::ask::TurnsNow { conversations };
    let places = works.iter().filter_map(|one| one.place.clone());
    let (turns, _) = futures::try_join!(host.query(turns), name_rooms(&host, &rooms, places))?;
    let turns = turns.iter().filter_map(Open::read);
    let turns = turns.map(|turn: TurnNow| (turn.conversation, Turn::from(turn)));
    let turns: BTreeMap<u64, Turn> = turns.collect();
    let does = works.iter().map(|one| {
        let turn = turns.get(&one.conversation);
        (one.conversation, Doing::at_work(turn))
    });
    Ok(does.collect())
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

/// A network no program asks models for holds no account of any provider.
fn none_without_model<T: Default>(read: Result<T, Error>) -> Result<T, Error> {
    match read {
        Err(refusal) if refusal.code == program::code::UNSUPPORTED => Ok(T::default()),
        read => read,
    }
}

/// The word of the provider whose accounts in model answer agents whose settings name `provider`. None
/// where a program does their turns itself.
pub(crate) async fn accounts_of(host: &Host, provider: String) -> Result<Option<String>, Error> {
    host.query(harness_contract::ask::AccountsOf { provider })
        .await
}

/// Whether a turn would be answered now, as harness says it.
pub(crate) async fn serving(host: Host, of: ServingOf) -> Result<Option<Serving>, Error> {
    let asked = harness_contract::ask::Serving { of };
    let said = host.query(asked).await?;
    Ok(said.and_then(|said| said.read()))
}

/// Why nobody would answer a turn now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Unserved {
    /// An account of the provider people call so is missing.
    NoAccount(String),
    /// In the words of whoever would take the turn.
    Held(String),
}

impl Unserved {
    /// None too of a turn that somebody will take by itself, and of an agent nobody asks, paused or gone.
    pub(crate) fn by(serving: &Serving, standing: identity_role::Standing) -> Option<Unserved> {
        let is_asked = standing == identity_role::Standing::Active;
        let why = serving.held.clone().filter(|_| is_asked)?;
        let provider = serving.accounts_of.clone();
        let provider = provider.filter(|_| serving.lacks_an_account);
        Some(provider.map_or(Unserved::Held(why), Unserved::NoAccount))
    }
}

impl Card {
    /// Why nobody would answer it if it were asked something new.
    pub(crate) fn unserved(&self) -> Option<Unserved> {
        Unserved::by(self.serving.as_ref()?, self.setup.standing)
    }

    /// Whether somebody takes the turns of a conversation it is at work in, though nobody a new one's.
    pub(crate) fn goes_on(&self) -> bool {
        let mut at_work = self.at_work.iter().map(|one| one.now.conversation);
        at_work.any(|one| {
            let serving = self.serving_in.get(&one);
            serving.is_some_and(|serving| serving.held.is_none())
        })
    }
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
    let kept = file_reads::writers::kept(host, path).await?;
    Ok(kept.map_or(Changing::Anyone, |kept| Changing::Guarded {
        at: kept.at,
        owner: kept.owned.owner,
        write: kept.owned.write,
    }))
}

#[derive(PartialEq)]
pub(crate) struct Detail {
    /// `None` once no script hands the account to harness
    pub setup: Option<AgentSetup>,
    pub account: Option<Known>,
    pub external: bool,
    pub config_writers: Option<Changing>,
    /// whether the reader may start its conversations, as harness answers
    pub may_start: bool,
    pub threads: Vec<ThreadRow>,
    /// each conversation's topic, by its id, for those whose agent set one
    pub topics: HashMap<u64, String>,
    pub tools: Vec<ToolOf>,
    pub failing: HashMap<u64, FinalError>,
    pub agent: u64,
    pub closed: bool,
    pub more: bool,
    /// where its current conversation's place opens
    pub opening: Option<Opening>,
    pub done_whole: DoneWhole,
}

/// What a program that does an agent's turns whole says of it: nothing where none does.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct DoneWhole {
    /// The plans of a person's own that its answers use up.
    pub plans: Vec<Plan>,
    pub hiding: Option<Hiding>,
    /// Whether closing a conversation ends the agent there. None: nothing of it goes on between answers.
    pub closing_ends: Option<bool>,
}

/// Whether an agent hides what its steps hold, and the op that turns that the other way.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hiding {
    pub is_on: bool,
    pub switches: Call,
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
    pub fn ownership(&self) -> &Ownership {
        self.account
            .as_ref()
            .and_then(|known| known.answers.as_ref())
            .unwrap_or(&Ownership::Anyone)
    }

    fn lists(&mut self, rows: Vec<SessionRow>) {
        for row in rows {
            let session = row.session;
            let id = session.row.id;
            if let Some(error) = row.error {
                self.failing.insert(id, error);
            }
            if let Some(topic) = session.topic {
                self.topics.insert(id, topic);
            }
            self.threads.push(session.row);
        }
    }
}

/// One that fails at it leaves the rest of the agent to be read.
async fn done_whole(
    host: &Host,
    agent: u64,
    setup: Option<&AgentSetup>,
) -> Result<DoneWhole, Error> {
    let reached = setup.and_then(|setup| setup.configured.reached());
    let Some(provider) = reached.map(|reached| reached.provider.to_owned()) else {
        return Ok(DoneWhole::default());
    };
    match said_by_who_does(host, provider, agent).await {
        Err(refusal) if !host::unanswered(&refusal) => {
            crate::log_refused(host, "what an agent's provider says of it", &refusal);
            Ok(DoneWhole::default())
        }
        said => said,
    }
}

/// Asked of the program that takes the turns: the one the settings name, or the one that says it works
/// through. A provider named by a word, which no program runs under, is one the network has accounts of.
async fn said_by_who_does(host: &Host, provider: String, asker: u64) -> Result<DoneWhole, Error> {
    let Some(named) = renamed::Names::default().now(host, &provider).await? else {
        return Ok(DoneWhole::default());
    };
    let through = host.query_of(&named, harness_provider_trait::ask::Through);
    let program = host::known(through.await)?.flatten().unwrap_or(named);
    let asked = harness_provider_trait::ask::Of {
        provider,
        asker: Some(asker),
    };
    let known = host::known(host.query_of(&program, asked).await)?.flatten();
    let Some(known) = known.and_then(|known| known.read()) else {
        return Ok(DoneWhole::default());
    };
    let hiding = (known.hides_steps.0.zip(known.switches_hiding.0)).map(|(is_on, body)| Hiding {
        is_on,
        switches: Call {
            target: program,
            body,
        },
    });
    Ok(DoneWhole {
        plans: known.plans.0.iter().filter_map(Open::read).collect(),
        hiding,
        closing_ends: known.closing_ends.0,
    })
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

async fn account(host: &Host, agent: u64) -> Result<Option<Known>, Error> {
    let are = vec![Reference::Account(agent)];
    let known = host.query(identity_role::ask::Who { are }).await?;
    Ok(known
        .into_iter()
        .flatten()
        .next()
        .and_then(|known| known.read()))
}

pub(crate) async fn detail(
    host: Host,
    rooms: Rooms,
    shown: Shown,
    listed: bool,
) -> Result<Detail, Error> {
    let Shown { agent, reader, .. } = shown;
    let setup = setup(&host, agent);
    let account = account(&host, agent);
    let activity = async {
        let tools = host.query(harness_contract::ask::ToolKinds { agent });
        futures::try_join!(sessions(&host, shown), tools)
    };
    let (setup, account, ((rows, more), tools)) = if listed {
        futures::try_join!(setup, account, activity)?
    } else {
        let (setup, account) = futures::try_join!(setup, account)?;
        let activity = match setup {
            Some(_) => activity.await?,
            None => ((Vec::new(), false), Vec::new()),
        };
        (setup, account, activity)
    };
    let external = match account.as_ref() {
        Some(known) => elsewhere(&host, &mut renamed::Names::default(), known, reader).await?,
        None => false,
    };
    let tools = tools.iter().filter_map(Open::read).collect();
    let config_writers = async {
        Ok::<_, Error>(match &setup {
            Some(setup) if runs_here(&setup.configured) => {
                Some(file_writers(&host, &setup.path).await?)
            }
            _ => None,
        })
    };
    let may_start = async {
        let is_run_here = setup
            .as_ref()
            .is_some_and(|setup| runs_here(&setup.configured));
        match reader.filter(|_| is_run_here) {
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
    let done_whole = done_whole(&host, agent, setup.as_ref());
    let (config_writers, may_start, opening, _, done_whole) =
        futures::try_join!(config_writers, may_start, opening, names, done_whole)?;
    let mut detail = Detail {
        setup,
        account,
        external,
        config_writers,
        may_start,
        threads: Vec::new(),
        topics: HashMap::new(),
        tools,
        failing: HashMap::new(),
        agent,
        closed: shown.closed,
        more,
        opening,
        done_whole,
    };
    detail.lists(rows);
    Ok(detail)
}

#[derive(PartialEq)]
pub(crate) struct Transcript {
    pub thread: ThreadRow,
    // when the conversation's first frame was written: when it opened
    pub first: Option<u64>,
    pub held: Vec<Body>,
    /// the frames left out of the model's view, which it reads in parts
    pub withheld: Vec<WithheldFrame>,
    pub setup: Option<AgentSetup>,
    pub topic: Option<String>,
    pub tally: Tally,
    pub under_way: Vec<UnderWay>,
    pub opening: Option<Opening>,
    pub failing: Option<FinalError>,
    /// `DoneWhole::closing_ends`.
    pub closing_ends: Option<bool>,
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

    pub fn of(parts: Parts) -> Transcript {
        Transcript {
            thread: parts.thread,
            first: parts.first,
            held: parts.held,
            withheld: parts.withheld,
            setup: parts.setup,
            topic: parts.topic,
            tally: parts.tally,
            under_way: parts.under_way,
            opening: parts.opening,
            failing: parts.failing,
            closing_ends: parts.closing_ends,
        }
    }

    pub fn moved(&mut self, parts: Parts) {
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
        self.closing_ends = parts.closing_ends;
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
    pub closing_ends: Option<bool>,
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
    let (opening, done_whole) = futures::join!(
        Opening::of_thread(&host, &thread),
        done_whole(&host, thread.agent, setup.as_ref()),
    );
    let closing_ends = done_whole?.closing_ends;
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
        closing_ends,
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
    host.query_all(|page| harness_contract::ask::WithheldFrames { thread, page })
        .await
}

async fn under_way(host: &Host, thread: u64) -> Result<Vec<UnderWay>, Error> {
    host.query_all(|page| harness_contract::ask::UnderWay { thread, page })
        .await
}

pub(crate) async fn frames(
    host: Host,
    thread: u64,
    from: u64,
    count: u64,
) -> Result<Vec<Frame>, Error> {
    let mut read: Vec<Frame> = Vec::new();
    let mut after = None;
    loop {
        let left = count.saturating_sub(read.len() as u64);
        let asked = harness_contract::ask::FramesFrom {
            thread,
            from,
            page: PageRequest::resume(after, left),
        };
        let page = host.query(asked).await?;
        read.extend(page.items);
        let is_whole = read.len() as u64 >= count;
        after = page.next.filter(|_| !is_whole);
        if after.is_none() {
            return Ok(read);
        }
    }
}

// a provider's own models as harness last listed them
#[derive(PartialEq)]
pub(crate) struct Offered {
    pub provider: String,
    pub models: Vec<ProviderModel>,
}

pub(crate) async fn models(host: Host, provider: String) -> Result<Offered, Error> {
    let models = host
        .query_all(|page| harness_contract::ask::ProviderModels {
            provider: provider.clone(),
            page,
        })
        .await?;
    Ok(Offered { provider, models })
}

// a provider the network holds accounts of, which a setup form picks from: how many it holds and how
// many of them are ready now
#[derive(PartialEq)]
pub(crate) struct Provided {
    /// The word its accounts, models and prices are kept by.
    pub provider: String,
    /// How the settings of a new agent name it. Others may name it by the word.
    pub in_settings: String,
    /// What people call it.
    pub name: String,
    pub naming: Option<Naming>,
    pub accounts: usize,
    pub serving: usize,
}

impl Provided {
    fn of(known: Provider) -> Provided {
        let accounts = known.accounts.0;
        Provided {
            name: known.name.0.unwrap_or_else(|| known.word.clone()),
            in_settings: known.adapter.0.unwrap_or_else(|| known.word.clone()),
            naming: known.naming.0,
            provider: known.word,
            accounts: accounts.map_or(0, |accounts| accounts.held as usize),
            serving: accounts.map_or(0, |accounts| accounts.ready as usize),
        }
    }

    pub fn is_named_by(&self, settings: &str) -> bool {
        settings == self.provider || settings == self.in_settings
    }
}

pub(crate) async fn providers(host: Host) -> Result<Vec<Provided>, Error> {
    let of_every_kind = harness_provider_trait::ask::Providers {
        needs: None,
        asker: None,
    };
    let held = host.query(of_every_kind).await;
    let held = none_without_model(held)?;
    let held = held.iter().filter_map(Open::read);
    let mut providers: Vec<Provided> = held.map(Provided::of).collect();
    providers.sort_by(|a, b| a.provider.cmp(&b.provider));
    Ok(providers)
}

/// What stands at a path: the snapshot it was read at, which an edit of it is based on, and the file.
pub(crate) struct Standing {
    pub snapshot: Option<files_trait::Snapshot>,
    pub file: Option<StandingFile>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct StandingFile {
    pub bytes: Vec<u8>,
    pub exec: bool,
    pub meta: BTreeMap<String, String>,
}

pub(crate) async fn standing(host: &Host, path: &str) -> Result<Standing, String> {
    let said = |refusal: Error| design::sentence(&refusal);
    let asked = files_trait::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let stood = host.query(asked).await.map_err(said)?;
    let file = match stood.entry.map(|entry| (entry.node, entry.meta)) {
        Some((files_trait::Node::File { file, exec, .. }, meta)) => Some(StandingFile {
            bytes: file_reads::bytes(host, &file).await.map_err(said)?,
            exec,
            meta,
        }),
        _ => None,
    };
    Ok(Standing {
        snapshot: stood.snapshot,
        file,
    })
}

pub(crate) async fn called_at(
    host: Host,
    rooms: Rooms,
    agent: u64,
    place: &str,
) -> Result<(Names, RoomNames), Error> {
    let place = Place::of_key(place);
    let channel = place.clone().and_then(room_of);
    let peers = channel.as_deref().and_then(rooms_trait::direct::peers);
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
