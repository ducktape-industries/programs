//! Every read the screens make: the roster (harness's cards, the accounts, the rooms
//! its conversations sit in), one agent in full (who writes, topics, tallies, bound
//! conversations), one transcript as far as its list shows it, the models and services.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use egress::RegisteredService;
use harness::{
    AgentSetup, Asking, Awaited, BlobId, Body, ConversationModel, FinalError, Frame, PageResponse,
    Partial, ProviderModel, ProviderRouteRow, Session, SessionStatus, Spoken, Tally, ThreadRow,
    ToolInfo, Usage, WaitRow, WithheldFrame,
};
use identity::{Ownership, PageRequest};
use policy_view::link;
use program::Writers;
use view::prelude::*;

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
    pub failing: Vec<u64>,
    // member nodes that serve its model's service, once its configuration names a model
    pub serving: Option<usize>,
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
    let spoken = cards
        .iter()
        .flat_map(|card| card.newest.iter().chain(&card.asking));
    let channels = spoken.filter_map(|said| room_of(&said.thread.place));
    name_rooms(&host, &rooms, channels.collect()).await?;
    let agents = cards
        .into_iter()
        .map(|card| {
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
                    .map(|failing| failing.error.thread)
                    .collect(),
                serving: card.serving.map(|serving| serving as usize),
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
    pub offers: Vec<resources::OfferView>,
    pub next: Vec<Next>,
    pub placed: Vec<harness::PlacedTurn>,
    pub tiers: Vec<Ranked>,
    pub offered: Vec<harness::AccountBudget>,
}

#[derive(PartialEq)]
pub(crate) struct Ranked {
    pub kind: String,
    pub provider: u64,
    pub tier: u32,
}

#[derive(PartialEq)]
pub(crate) struct Next {
    pub provider: String,
    pub choice: Option<resources::Choice>,
}

pub(crate) fn askers<'a>(
    agents: impl IntoIterator<Item = (&'a AgentSetup, u64)>,
) -> Vec<(String, u64)> {
    let mut newest: Vec<(String, u64, u64)> = Vec::new();
    for (setup, moved) in agents {
        let harness::Configured::Routed { provider, .. } = &setup.configured else {
            continue;
        };
        match newest.iter_mut().find(|(held, _, _)| held == provider) {
            Some(held) if held.2 < moved => *held = (provider.clone(), setup.agent, moved),
            Some(_) => {}
            None => newest.push((provider.clone(), setup.agent, moved)),
        }
    }
    newest
        .into_iter()
        .map(|(provider, agent, _)| (provider, agent))
        .collect()
}

pub(crate) async fn budget(
    host: &Host,
    askers_known: Option<Vec<(String, u64)>>,
) -> Result<Budgeted, Error> {
    let report = host.query(harness::ask::BudgetFacts).await?;
    let routes = host
        .query_all(|after| harness::ask::ProviderRoutes { page: page(after) })
        .await?;
    let placed = host
        .query_all(|after| harness::ask::Placed { page: page(after) })
        .await?;
    let askers = match askers_known {
        Some(askers) => askers,
        None => {
            let cards = host
                .query_all(|after| harness::ask::Cards { page: page(after) })
                .await?;
            askers(cards.iter().map(|card| (&card.setup, card.last_time)))
        }
    };
    let mut offers = Vec::new();
    let mut next = Vec::new();
    let mut tiers = Vec::new();
    for route in &routes {
        let spec = harness::model_spec(&route.provider, None);
        let kind = spec.kind.clone();
        let offered = match host
            .query_all(|after| resources::ask::Offers {
                kind: kind.clone(),
                page: page(after),
            })
            .await
        {
            Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
            read => read?,
        };
        let mut providers: Vec<u64> = offered.iter().map(|view| view.offer.provider).collect();
        providers.sort_unstable();
        providers.dedup();
        for provider in providers {
            let asked = resources::ask::Admission {
                kind: kind.clone(),
                provider,
            };
            let admission = host.query(asked).await?;
            tiers.push(Ranked {
                kind: kind.clone(),
                provider,
                tier: admission.map_or(0, |admission| admission.tier),
            });
        }
        offers.extend(offered);
        let asker = askers
            .iter()
            .find(|(provider, _)| *provider == route.provider);
        let Some((_, by)) = asker else {
            continue;
        };
        let choice = host
            .query(resources::ask::Choice { spec, by: *by })
            .await
            .ok();
        next.push(Next {
            provider: route.provider.clone(),
            choice,
        });
    }
    Ok(Budgeted {
        offered: offered_rows(&report.budget.accounts, &offers),
        report,
        routes,
        offers,
        next,
        placed,
        tiers,
    })
}

pub(crate) fn offered_rows(
    read: &[harness::AccountBudget],
    offers: &[resources::OfferView],
) -> Vec<harness::AccountBudget> {
    let mut rows: Vec<harness::AccountBudget> = Vec::new();
    let mut taking_first: Vec<&resources::OfferView> = offers.iter().collect();
    taking_first
        .sort_by_key(|view| !(view.admitted && view.offer.state == resources::OfferState::Ready));
    for view in taking_first {
        let offered = &view.offer.offer;
        let resources::Reach::Egress { service, .. } = &offered.reach else {
            continue;
        };
        if rows.iter().any(|row| row.account == offered.name) {
            continue;
        }
        let newest = read
            .iter()
            .filter(|row| row.account == offered.name)
            .max_by_key(|row| row.time);
        let beat = view.beat.as_ref();
        let windows = beat.map(beaten).unwrap_or_default();
        let height = beat.map_or(0, |beat| beat.height);
        let resets_read = !windows.is_empty() && windows.iter().all(|window| window.reset != 0);
        let row = match newest {
            None => harness::AccountBudget {
                service: service.clone(),
                account: offered.name.clone(),
                label: Some(offered.name.clone()),
                organization: None,
                status: None,
                fallback: None,
                error: None,
                height,
                time: 0,
                windows,
            },
            Some(row) if row.service == *service && height > row.height && resets_read => {
                harness::AccountBudget {
                    status: None,
                    fallback: None,
                    error: None,
                    height,
                    windows,
                    ..row.clone()
                }
            }
            Some(_) => continue,
        };
        rows.push(row);
    }
    rows
}

fn beaten(beat: &resources::BeatRow) -> Vec<harness::WindowOutlook> {
    let reading = |name: &str| {
        let found = beat.readings.iter().find(|(read, _)| read == name);
        found.map(|(_, value)| *value)
    };
    let windows = [("five_hour", "5h"), ("weekly", "7d")];
    let shown = windows.into_iter().filter_map(|(read, name)| {
        let percent = reading(read)?.min(100);
        let reset = reading(&format!("{read}_resets")).unwrap_or(0);
        Some(harness::WindowOutlook {
            name: name.to_owned(),
            utilization: format!("{}", percent as f64 / 100.),
            used: percent * (harness::WHOLE_WINDOW / 100),
            reset,
            status: None,
            since: 0,
            runs_out: None,
        })
    });
    shown.collect()
}

/// How many member nodes the chain would elect for `service` now.
async fn served(host: &Host, service: &str) -> Result<usize, Error> {
    let asked = egress::ask::Serving {
        service: service.to_owned(),
    };
    Ok(host.query(asked).await?.len())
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
    // the frames read, one run from frame `from` on: those the list showed, and every one since
    pub frames: Vec<Frame>,
    pub from: u64,
    // when the conversation's first frame was written: when it opened
    pub first: Option<u64>,
    /// the input waiting behind the loop
    pub held: Vec<Body>,
    /// the frames left out of the model's view, which it reads in parts
    pub withheld: Vec<WithheldFrame>,
    pub setup: Option<AgentSetup>,
    /// member nodes that serve the agent's model's service, once it names one
    pub serving: Option<usize>,
    pub partial: Option<Partial>,
    pub topic: Option<String>,
    pub tally: Tally,
    // harness's egress requests still open that the conversation waits on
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

    // the frames just above those read, read as the list reached them
    pub fn reached(&mut self, mut earlier: Vec<Frame>) {
        earlier.retain(|frame| frame.seq < self.from);
        let Some(top) = earlier.first() else {
            return;
        };
        self.from = top.seq;
        earlier.append(&mut self.frames);
        self.frames = earlier;
        self.opened();
    }

    pub fn moved(&mut self, delta: Delta) {
        if let Some(thread) = delta.thread {
            self.thread = thread;
        }
        let next = self.next();
        let newer = delta.frames.into_iter().filter(|frame| frame.seq >= next);
        self.frames.extend(newer);
        self.opened();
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
        if let Some((setup, serving)) = delta.setup {
            self.setup = setup;
            self.serving = serving;
        }
    }

    fn opened(&mut self) {
        if self.first.is_none() {
            let first = self.frames.first().filter(|frame| frame.seq == 1);
            self.first = first.map(|frame| frame.time);
        }
    }
}

// the frames of `thread` from frame `from` on, every one
async fn frames_from(host: &Host, thread: u64, from: u64) -> Result<Vec<Frame>, Error> {
    host.query_all(|after| harness::ask::FramesFrom {
        thread,
        from,
        page: page(after),
    })
    .await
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

async fn served_setup(
    host: &Host,
    thread: u64,
) -> Result<(Option<AgentSetup>, Option<usize>), Error> {
    let setup = card(host, thread).await?;
    let service = setup
        .as_ref()
        .and_then(|setup| setup.configured.reached())
        .map(|reached| reached.service.to_owned());
    let serving = match service {
        Some(service) => Some(served(host, &service).await?),
        None => None,
    };
    Ok((setup, serving))
}

// a conversation opened: its row, its frames from `from` on (from the frame after its last,
// none, unless a read before held more), and all else its screen shows besides its calls
pub(crate) async fn transcript(
    host: Host,
    id: u64,
    from: Option<u64>,
    rooms: Rooms,
) -> Result<Option<Transcript>, Error> {
    let Some(thread) = host.query(harness::ask::Thread { thread: id }).await? else {
        return Ok(None);
    };
    let from = from.unwrap_or(thread.frames + 1);
    let frames = async {
        let frames = frames_from(&host, id, from).await?;
        let first = match frames.first().filter(|frame| frame.seq == 1) {
            Some(frame) => Some(frame.time),
            None => opened_at(&host, id).await?,
        };
        Ok::<_, Error>((frames, first))
    };
    let (
        (frames, first),
        _,
        held,
        withheld,
        partial,
        topic,
        tally,
        (setup, serving),
        waits,
        armed,
        failing,
    ) = futures::try_join!(
        frames,
        name_rooms(&host, &rooms, room_of(&thread.place).into_iter().collect()),
        host.query(harness::ask::Held { thread: id }),
        host.query(harness::ask::Withheld { thread: id }),
        host.query(harness::ask::Partial { thread: id }),
        topic(&host, id),
        tally(&host, id),
        served_setup(&host, id),
        waits(&host, &thread),
        armed(&host, id),
        failing_of(&host, &thread),
    )?;
    Ok(Some(Transcript {
        thread,
        frames,
        from,
        first,
        held,
        withheld,
        setup,
        serving,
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
    pub frames: Vec<Frame>,
    pub held: Option<Vec<Body>>,
    pub withheld: Option<Vec<WithheldFrame>>,
    pub partial: Option<Option<Partial>>,
    pub topic: Option<Option<String>>,
    pub tally: Option<Tally>,
    pub setup: Option<(Option<AgentSetup>, Option<usize>)>,
    pub waits: Option<Vec<Wait>>,
    pub armed: Option<Vec<WaitRow>>,
    pub failing: Option<Option<FinalError>>,
}

pub(crate) async fn delta(
    host: Host,
    id: u64,
    next: u64,
    touched: Touched,
) -> Result<Delta, Error> {
    let thread = host.query(harness::ask::Thread { thread: id }).await?;
    // a wait starts or ends only with a write to the row or to a call: egress's blocks alone
    // move none
    let moved = touched.row || !touched.calls.is_empty();
    let waits = match (&thread, moved) {
        (Some(row), true) => Some(waits(&host, row).await?),
        _ => None,
    };
    let frames = match touched.frames {
        true => frames_from(&host, id, next).await?,
        false => Vec::new(),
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
        true => Some(served_setup(&host, id).await?),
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
        frames,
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

// the frames of `thread` from `from` up to the first one read, `before`
pub(crate) async fn earlier(
    host: Host,
    thread: u64,
    from: u64,
    before: u64,
) -> Result<Vec<Frame>, Error> {
    let span = PageRequest {
        after: None,
        limit: Some(before - from),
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
    // the member nodes serving each of its services, in its order
    pub nodes: Vec<usize>,
    // whose it is and its policy, as ownership says, for the reader
    pub standing: policy_view::Standing,
}

impl Route {
    pub fn serving(&self) -> usize {
        self.nodes.first().copied().unwrap_or_default()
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

// a service the routes form offers, with how many member nodes serve it now.
#[derive(PartialEq)]
pub(crate) struct Offer {
    pub row: RegisteredService,
    pub serving: usize,
}

pub(crate) async fn offers(host: Host) -> Result<Vec<Offer>, Error> {
    let rows = host
        .query_all(|after| egress::ask::Services { page: page(after) })
        .await?;
    let mut offers = Vec::new();
    for row in rows {
        let serving = served(&host, &row.name).await?;
        offers.push(Offer { row, serving });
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

// one of harness's egress requests still open: what it waits for, at which node, since when
#[derive(PartialEq)]
pub(crate) struct Wait {
    pub id: u64,
    pub node: Vec<u8>,
    pub made: u64,
    pub on: Awaited,
}

// what `thread` and its calls wait on at egress, read only while it waits: every node's
// assigned requests, harness's kept, another thread's reply left out
pub(crate) async fn waits(host: &Host, thread: &ThreadRow) -> Result<Vec<Wait>, Error> {
    let idle = thread.asking == Asking::Idle && thread.open_calls == 0;
    if thread.closed || idle {
        return Ok(Vec::new());
    }
    let nodes = host
        .query_all(|after| egress::ask::Nodes { page: page(after) })
        .await?;
    let mut waits = Vec::new();
    for node in nodes {
        let assigned = host.query(egress::ask::Assigned { key: node.key }).await?;
        for row in assigned {
            if row.requester != harness::PROGRAM {
                continue;
            }
            let Some(on) = harness::awaited(&row.request, &row.delivery) else {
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
                    made: row.made,
                    on,
                });
            }
        }
    }
    Ok(waits)
}
