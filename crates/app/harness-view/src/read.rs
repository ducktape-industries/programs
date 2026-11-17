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
    Partial, ProviderModel, ProviderRouteRow, Session, SessionStatus, Spoken, Tally, ThreadRow,
    ToolInfo, Usage, WaitRow, WaitsNotOver, WithheldFrame,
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

    pub fn party(&self, party: &ownership::Party) -> String {
        match party {
            ownership::Party::Account(number) => self.name(*number),
            party => party.to_string(),
        }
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
                failing: failing
                    .iter()
                    .filter(|failing| failing.agent == number)
                    .cloned()
                    .collect(),
                serving: card.serving.map(|serving| serving as usize),
                waits,
                setup: card.setup,
            }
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
    })
}

#[derive(PartialEq)]
pub(crate) struct Budgeted {
    pub report: harness::BudgetFactsReport,
    pub routes: Vec<ProviderRouteRow>,
    pub held: Vec<model::Held>,
    pub placed: Vec<harness::PlacedTurn>,
    pub offered: Vec<harness::AccountBudget>,
}

pub(crate) async fn budget(host: &Host) -> Result<Budgeted, Error> {
    let report = host.query(harness::ask::BudgetFacts).await?;
    let routes = host
        .query_all(|after| harness::ask::ProviderRoutes { page: page(after) })
        .await?;
    let placed = host
        .query_all(|after| harness::ask::Placed { page: page(after) })
        .await?;
    let routed = |held: &model::Held| {
        let mut services = routes.iter().flat_map(|route| route.services.iter());
        services.any(|named| named.service == held.account.provider)
    };
    let held: Vec<model::Held> = held_accounts(host)
        .await?
        .into_iter()
        .filter(routed)
        .collect();
    Ok(Budgeted {
        offered: offered_rows(&report.budget.accounts, &held),
        report,
        routes,
        held,
        placed,
    })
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

pub(crate) fn offered_rows(
    read: &[harness::AccountBudget],
    held: &[model::Held],
) -> Vec<harness::AccountBudget> {
    let unread = held.iter().filter(|held| {
        let account = &held.account;
        let named = |row: &harness::AccountBudget| {
            row.service == account.provider && row.account == account.name
        };
        !read.iter().any(named)
    });
    let row = |held: &model::Held| harness::AccountBudget {
        service: held.account.provider.clone(),
        account: held.account.name.clone(),
        label: Some(held.account.name.clone()),
        organization: None,
        status: None,
        fallback: None,
        error: None,
        height: 0,
        time: 0,
        windows: Vec::new(),
    };
    unread.map(row).collect()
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
        if let Some(partial) = delta.partial {
            self.partial = partial;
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
    let (first, _, held, withheld, partial, topic, tally, setup, waits, armed, failing) = futures::try_join!(
        opened_at(&host, id),
        name_rooms(&host, &rooms, room_of(&thread.place).into_iter().collect()),
        host.query(harness::ask::Held { thread: id }),
        host.query(harness::ask::Withheld { thread: id }),
        host.query(harness::ask::Partial { thread: id }),
        topic(&host, id),
        tally(&host, id),
        card(&host, id),
        waits(&host, &thread),
        armed(&host, id),
        failing_of(&host, &thread),
    )?;
    Ok(Some(Transcript {
        frames: Vec::new(),
        from: thread.frames + 1,
        thread,
        first,
        held,
        withheld,
        setup,
        partial,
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
    pub partial: Option<Option<Partial>>,
    pub topic: Option<Option<String>>,
    pub tally: Option<Tally>,
    pub setup: Option<Option<AgentSetup>>,
    pub waits: Option<Vec<Wait>>,
    pub armed: Option<Vec<WaitRow>>,
    pub failing: Option<Option<FinalError>>,
}

pub(crate) async fn delta(host: Host, id: u64, touched: Touched) -> Result<Delta, Error> {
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
        true => Some(host.query(harness::ask::Partial { thread: id }).await?),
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

#[derive(PartialEq)]
pub(crate) struct Route {
    pub row: ProviderRouteRow,
    // the ready accounts of each of its services, in its order
    pub nodes: Vec<usize>,
    // whose it is and its policy, as ownership says, for the reader
    pub standing: policy_view::Standing,
}

impl Route {
    pub fn serving(&self) -> usize {
        self.nodes.iter().sum()
    }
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

pub(crate) async fn routes(host: Host, me: Option<u64>) -> Result<Vec<Route>, Error> {
    let reader = me.map(ownership::Party::Account);
    let rows = host
        .query_all(|after| harness::ask::ProviderRoutes { page: page(after) })
        .await?;
    let mut routes = Vec::new();
    for row in rows {
        let mut nodes = Vec::new();
        for entry in &row.services {
            nodes.push(served(&host, &entry.service).await?);
        }
        let held = crate::policies::route_item(&row.provider);
        let standing = policy_view::item::standing(host.clone(), held, reader.clone()).await?;
        routes.push(Route {
            row,
            nodes,
            standing,
        });
    }
    Ok(routes)
}

// a provider name model holds accounts under, which the routes form offers: its holder, how many
// accounts it holds and how many of them are ready now
#[derive(PartialEq)]
pub(crate) struct Offer {
    pub name: String,
    pub holder: Option<u64>,
    pub accounts: usize,
    pub serving: usize,
}

pub(crate) async fn offers(host: Host) -> Result<Vec<Offer>, Error> {
    let mut offers: Vec<Offer> = Vec::new();
    for held in held_accounts(&host).await? {
        let name = held.account.provider;
        match offers.iter_mut().find(|offer| offer.name == name) {
            Some(offer) => offer.accounts += 1,
            None => offers.push(Offer {
                name,
                holder: None,
                accounts: 1,
                serving: 0,
            }),
        }
    }
    for offer in &mut offers {
        let asked = model::ask::Provider {
            name: offer.name.clone(),
        };
        offer.holder = host.query(asked).await?;
        offer.serving = served(&host, &offer.name).await?;
    }
    Ok(offers)
}

pub(crate) async fn file(host: &Host, path: &str, at: Option<BlobId>) -> Result<Vec<u8>, String> {
    let mut at = at;
    let mut bytes = Vec::new();
    loop {
        let asked = files::ask::Read {
            path: path.to_owned(),
            at,
            offset: bytes.len() as u64,
            len: files::CHUNK_SIZE,
        };
        let answered = host.query(asked).await;
        let not_found = answered
            .as_ref()
            .is_err_and(|refusal| refusal.code == files::code::NOT_FOUND);
        let read_at_a_pruned_snapshot = at.is_some() && not_found;
        if read_at_a_pruned_snapshot {
            at = None;
            bytes.clear();
            continue;
        }
        let contents = answered.map_err(|refusal| design::sentence(&refusal))?;
        // a read short of the size it states would never end
        if contents.bytes.is_empty() && !contents.eof {
            return Err(format!("{path} ended before the size files gives it."));
        }
        at = Some(contents.snapshot);
        bytes.extend(contents.bytes);
        if contents.eof {
            return Ok(bytes);
        }
    }
}

/// The thread at `place`: the open one, else the last one there.
pub(crate) async fn thread_at(host: Host, agent: u64, place: String) -> Result<Option<u64>, Error> {
    let asked = harness::ask::ThreadAt { agent, place };
    Ok(host.query(asked).await?.map(|thread| thread.id))
}

// one of harness's model calls still open: what it waits for, at which node, since when
#[derive(PartialEq)]
pub(crate) struct Wait {
    pub id: u64,
    pub node: Vec<u8>,
    pub made: u64,
    pub on: Awaited,
}

// what `thread` waits on at model, read only while it waits: the calls named to every node that
// holds an account, harness's kept, another thread's reply left out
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
    let mut waits = Vec::new();
    for node in nodes {
        let pending = host
            .query_all(|after| model::ask::Pending {
                node: node.clone(),
                page: page(after),
            })
            .await?;
        for row in pending {
            if row.requester != harness::PROGRAM {
                continue;
            }
            let Ok(ask) = abi::decode::<model::Ask>(&row.ask) else {
                continue;
            };
            let Some(on) = harness::awaited(&ask.head, &row.delivery) else {
                continue;
            };
            let theirs = match &on {
                Awaited::Reply { thread: id } => *id == thread.id,
                Awaited::Window { .. } | Awaited::Summary => true,
            };
            if theirs {
                waits.push(Wait {
                    id: row.id,
                    node: row.node,
                    made: row.assigned,
                    on,
                });
            }
        }
    }
    Ok(waits)
}
