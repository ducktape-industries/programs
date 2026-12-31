//! What the agents worked on over the last day, and what stopped or waits on the reader whenever it
//! last moved: each conversation by the resource it is about, how harness and that resource's program
//! say it stands, and its names, read for what is about to be drawn. `Shows` is all the page says.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{PageRequest, Place};
use notifier_trait::PanelsFor;
use store::standings::{Stage, Standing, Tone};
use view::accounts::{Names, Principal};
use view::labels::Standings;
use view::prelude::*;
use working_view::Hold;

use crate::day;
use crate::links::page_link;
use crate::places::Opening;
use crate::read::{Card, Rooms, Roster, name_rooms, room_of};
use crate::shelves::{self, Shelves, Top, Work, leave};
use crate::slot::Slot;
use crate::spoken::Given;
use crate::stats::Failing;
use crate::tokens::{HOUR, Range, window};
use crate::told::{Told, tell};
use crate::usage::{DAY, Tab};
use crate::{Agents, Look, Screen};

pub(crate) const ROUTE: &str = "work";

pub(crate) fn route(subject: &str) -> String {
    format!("{ROUTE}/{subject}")
}

impl Agents {
    /// The link of the page of what `about` names.
    pub(crate) fn link_to_work(&self, about: &About) -> Option<String> {
        page_link(&self.chain, &route(&about.key()))
    }
}

pub(crate) const DRAWN: usize = 5;
pub(crate) const MORE: usize = 10;

/// What a conversation is about: the resource it is bound to, else, in a room or nowhere, itself.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum About {
    Resource(String),
    Conversation(u64),
}

impl About {
    pub(crate) fn of(place: Option<&Place>, conversation: u64) -> About {
        match place {
            Some(place @ (Place::Resource { .. } | Place::Part { .. })) => {
                About::Resource(place.resource().key())
            }
            Some(Place::Channel { .. } | Place::Thread { .. }) | None => {
                About::Conversation(conversation)
            }
        }
    }

    pub(crate) fn key(&self) -> String {
        match self {
            About::Resource(key) => key.clone(),
            About::Conversation(conversation) => format!("~{conversation}"),
        }
    }

    pub(crate) fn of_key(key: &str) -> About {
        let conversation = key.strip_prefix('~').and_then(|of| of.parse().ok());
        conversation.map_or_else(|| About::Resource(key.to_owned()), About::Conversation)
    }
}

/// One conversation that moved in the last day, stopped or is at what waits on the reader.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seat {
    pub conversation: u64,
    pub agent: u64,
    pub place: Option<Place>,
    pub about: About,
    pub link: Option<String>,
    pub hours: Hourly,
    pub open: Option<OpenSeat>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OpenSeat {
    last_time: u64,
    hold: Option<Hold>,
}

impl Seat {
    pub(crate) fn last_moved(&self) -> u64 {
        let newest = || self.hours.keys().next_back().copied().unwrap_or_default();
        self.open.as_ref().map_or_else(newest, |row| row.last_time)
    }
}

/// The page that stands, and so which of the day's work it draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Everyones,
    Agents(u64),
    /// One piece of work, by its key.
    Subject(Option<String>),
}

impl Page {
    fn agent(&self) -> Option<u64> {
        match self {
            Page::Agents(agent) => Some(*agent),
            Page::Everyones | Page::Subject(_) => None,
        }
    }
}

/// What the shelves rest on that is read elsewhere.
pub(crate) struct Around<'a> {
    pub roster: &'a Roster,
    pub names: &'a Names,
    pub chain: &'a str,
    pub me: Option<u64>,
    pub look: Look,
    pub tip: u64,
}

impl<'a> Around<'a> {
    fn cards(&self, whose: Option<u64>) -> impl Iterator<Item = &'a Card> {
        let cards = self.roster.cards();
        cards.filter(move |card| whose.is_none_or(|agent| agent == card.setup.agent))
    }
}

/// All that says how the pieces of work stand beside the day's answers. While it is the same so are
/// they, and where it moved only the pieces it moved for are stood again.
#[derive(PartialEq)]
struct Basis {
    page: Page,
    /// Whether the page has shelves and the day is in.
    is_laid: bool,
    /// The hour the day begins at.
    from: u64,
    /// The agents whose work is listed.
    listed: BTreeSet<u64>,
    at_work: BTreeSet<u64>,
    failing: BTreeMap<u64, Stands>,
    failed_at: BTreeMap<u64, u64>,
    due: BTreeSet<u64>,
    me: Option<u64>,
    /// Those a piece of work waits for who are persons.
    people: BTreeSet<u64>,
    /// When the conversation each piece is named from was over.
    closed: BTreeMap<About, u64>,
}

impl Basis {
    /// Whether every piece that stood on `before`'s shelves may stand on these.
    fn lays_over(&self, before: &Basis) -> bool {
        let is_the_day = self.is_laid && before.is_laid && self.from == before.from;
        let is_whose = self.page.agent() == before.page.agent() && self.me == before.me;
        is_the_day && is_whose && self.listed == before.listed
    }
}

/// An hour or a block of the day answered: the shelves are laid once all that came with it is in.
pub(crate) struct Landed;

impl EventEmitter<Landed> for State {}

/// The day's work, everyone's or one agent's. `asked` is what its read took from the roster and the
/// clock, which no answer says.
#[derive(Default)]
pub(crate) struct State {
    whose: Option<u64>,
    page: Option<Page>,
    hours: BTreeMap<Hours, Slot<Moved>>,
    blocks: BTreeMap<u64, Block>,
    /// The conversations whose hours may have moved since the blocks were asked.
    restless: BTreeSet<u64>,
    due: Slot<BTreeSet<u64>>,
    due_to: Option<u64>,
    pieces: Pieces,
    pub opened: Loadable<()>,
    shelves: Shelves,
    basis: Option<Basis>,
    /// Whether an answer landed or the reader asked for more since the shelves were laid.
    is_stale: bool,
    pub shows: Shows,
    asked: Option<Day>,
    pub names: Reread<BTreeMap<About, Named>>,
    opened_as: Option<(About, String)>,
    /// What gave a conversation its work, by which one that is its own work is called.
    given: BTreeMap<u64, Given>,
    wanted: BTreeMap<About, ToName>,
    links: Linked,
    links_moved: bool,
    standings: Standings,
    owners: BTreeMap<About, Option<Standing>>,
    shown: BTreeMap<Shelf, usize>,
    told_of: BTreeSet<u64>,
    hour: Option<u64>,
    /// The day of the agent whose page stands, which draws apart from its shelves.
    day: Told<day::State>,
    chain: String,
    rooms: Rooms,
}

/// The agents that moved in the hours `[from, to)`, the conversations at work now and those whose asks
/// go unanswered, whenever that began.
#[derive(Clone, Debug, PartialEq)]
struct Day {
    agents: Vec<u64>,
    working: BTreeSet<u64>,
    failing: BTreeSet<u64>,
    from: u64,
    to: u64,
}

impl Day {
    fn of(whose: Option<u64>, around: &Around<'_>) -> Option<Day> {
        if around.tip == 0 {
            return None;
        }
        let (from, to) = window(around.tip, Range::Day);
        let moved = |card: &&Card| card.last_time.is_some_and(|last| last >= from);
        let moved = around.cards(whose).filter(moved);
        let mut agents: Vec<u64> = moved.map(|card| card.setup.agent).collect();
        agents.sort_unstable();
        let failing = around.cards(whose).flat_map(|card| &card.failing);
        Some(Day {
            agents,
            working: at_work_among(around.cards(whose)),
            failing: failing.map(|failing| failing.error.thread).collect(),
            from,
            to,
        })
    }

    fn named(&self) -> impl Iterator<Item = &u64> {
        self.working.iter().chain(&self.failing)
    }

    fn parts(&self) -> BTreeSet<Hours> {
        let current = self.to - HOUR;
        let of = |agent, from, to| Hours { agent, from, to };
        let agents = self.agents.iter();
        let parts = agents.flat_map(|agent| {
            let over = of(*agent, self.from, current);
            [over, of(*agent, current, self.to)]
        });
        parts.collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Hours {
    agent: u64,
    from: u64,
    to: u64,
}

/// The hours a conversation moved in, and the model calls it made in each.
pub(crate) type Hourly = BTreeMap<u64, u64>;

/// The hours of each conversation that moved.
type Moved = BTreeMap<u64, Hourly>;

/// What an answer about some hours says otherwise than the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Otherwise {
    Nothing,
    /// More calls, in hours their conversations were known to have moved in.
    Calls,
    /// Which hours a conversation moved in, or whether that can be read.
    Hours,
}

type Seats = BTreeMap<u64, Seat>;

/// The conversations of neighbouring numbers that keep a seat, and how each stands.
#[derive(Default)]
struct Block {
    moved: Moved,
    seats: Slot<Seats>,
}

impl Block {
    fn of(conversation: u64) -> u64 {
        conversation / PageRequest::default().limit()
    }

    fn of_one(&self, agent: u64) -> Block {
        let seats = self.seats.read.iter().flatten();
        let seats = seats.filter(|(_, seat)| seat.agent == agent);
        let seats: Seats = seats.map(|(at, seat)| (*at, seat.clone())).collect();
        let moved = self.moved.iter();
        let moved = moved.filter(|(conversation, _)| seats.contains_key(conversation));
        Block {
            moved: moved.map(|(at, hours)| (*at, hours.clone())).collect(),
            seats: Slot::from(Some(seats).filter(|seats| !seats.is_empty())),
        }
    }

    fn dated(&self, mut seats: Seats) -> Seats {
        for seat in seats.values_mut() {
            let hours = self.moved.get(&seat.conversation);
            seat.hours = hours.cloned().unwrap_or_default();
        }
        seats
    }

    /// The conversation moved in these hours alone. Says whether the block is of others by it.
    fn date(&mut self, conversation: u64, hours: Hourly, stays: bool) -> bool {
        match stays || !hours.is_empty() {
            true => self.moved.insert(conversation, hours).is_none(),
            false => self.moved.remove(&conversation).is_some(),
        }
    }
}

/// The conversations of each piece of work, and the pieces one of whose moved since the shelves were
/// laid.
#[derive(Default)]
struct Pieces {
    of: BTreeMap<About, BTreeSet<u64>>,
    moved: BTreeSet<About>,
}

impl Pieces {
    fn seated(&mut self, before: &Seats, after: &Seats) {
        for conversation in differing(before, after) {
            if let Some(seat) = before.get(conversation) {
                self.moved.insert(seat.about.clone());
                leave(&mut self.of, &seat.about, conversation);
            }
            if let Some(seat) = after.get(conversation) {
                self.moved.insert(seat.about.clone());
                let of = self.of.entry(seat.about.clone()).or_default();
                of.insert(*conversation);
            }
        }
    }
}

/// The link of each piece of work, and the pieces each link is of.
#[derive(Default)]
struct Linked {
    of: BTreeMap<About, String>,
    pieces: BTreeMap<String, BTreeSet<About>>,
}

impl Linked {
    /// Says whether the piece had another link, or none.
    fn put(&mut self, about: &About, link: Option<String>) -> bool {
        let before = self.of.get(about);
        if before == link.as_ref() {
            return false;
        }
        if let Some(before) = before {
            leave(&mut self.pieces, before, about);
        }
        match link {
            Some(link) => {
                let pieces = self.pieces.entry(link.clone()).or_default();
                pieces.insert(about.clone());
                self.of.insert(about.clone(), link);
            }
            None => {
                self.of.remove(about);
            }
        }
        true
    }
}

fn same_hours(one: Option<&Hourly>, other: Option<&Hourly>) -> bool {
    let one = one.into_iter().flat_map(BTreeMap::keys);
    one.eq(other.into_iter().flat_map(BTreeMap::keys))
}

/// The keys under which the two hold not the same.
fn differing<'a, K: Ord, V: PartialEq>(
    before: &'a BTreeMap<K, V>,
    after: &'a BTreeMap<K, V>,
) -> impl Iterator<Item = &'a K> {
    let moved = before
        .iter()
        .filter(|(key, held)| after.get(key) != Some(held));
    let came = after.keys().filter(|key| !before.contains_key(key));
    moved.map(|(key, _)| key).chain(came)
}

/// What a thing worked on is called, and what the one who leads there says it is about. One that
/// could not be read has none of it, which is known too.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Named {
    pub title: Option<String>,
    pub link: Option<String>,
    pub topic: Option<String>,
    room: Option<String>,
    closed_at: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Shelf {
    /// Stopped until someone moves it.
    Failing,
    /// Waiting on the reader.
    Yours,
    /// Waiting on someone else.
    Held,
    /// Unanswered by its model, which harness asks again by itself.
    Again,
    Working,
    Finished,
    Waiting,
}

/// How a piece of work stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stands {
    /// This conversation of it is at work now.
    Working,
    /// Its model asks go unanswered, for this reason, and nothing asks again.
    Failing(String),
    /// They go unanswered for this reason, and harness asks again by itself.
    Again(String),
    /// Until this moves.
    Held(Hold),
    /// Its program says it is under way, and no agent is at it or waits for anything.
    Stopped,
    /// Its program's own word of it.
    Said(String, Tone),
    /// Answered, with nothing left to wait for.
    Answered,
}

/// What came of a piece of work by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Finished,
    Open,
    Failed,
}

impl Stands {
    pub(crate) fn outcome(&self) -> Outcome {
        match self {
            Stands::Failing(_) => Outcome::Failed,
            Stands::Working
            | Stands::Again(_)
            | Stands::Held(_)
            | Stands::Stopped
            | Stands::Said(_, Tone::Quiet) => Outcome::Open,
            Stands::Said(..) | Stands::Answered => Outcome::Finished,
        }
    }

    pub(crate) fn hold(&self) -> Option<&Hold> {
        match self {
            Stands::Held(hold) => Some(hold),
            _ => None,
        }
    }
}

/// All that is drawn of the day.
#[derive(Default, PartialEq)]
pub(crate) struct Shows {
    landed: bool,
    refused: Option<Error>,
    pub shelves: Vec<Shelved>,
    pub others: Vec<Waited>,
    pub hours: Vec<(u64, usize)>,
    pub hour: Option<u64>,
}

/// A shelf as the page draws it: its first rows, how many it holds, and whether more are left.
#[derive(PartialEq)]
pub(crate) struct Shelved {
    pub shelf: Shelf,
    pub rows: Vec<Row>,
    pub count: usize,
    pub more: bool,
}

/// What waits on one person who is not the reader.
#[derive(PartialEq)]
pub(crate) struct Waited {
    pub account: u64,
    pub count: usize,
    pub oldest: Option<u64>,
    pub rows: Option<Vec<Row>>,
}

/// One piece of work as its row says it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub about: About,
    pub lead: Lead,
    pub stands: Stands,
    pub since: Option<u64>,
}

/// The conversation a row is drawn by, and whose and where it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lead {
    pub conversation: u64,
    pub agent: u64,
    pub place: Option<Place>,
    over: bool,
}

impl Lead {
    pub(crate) fn of(seat: &Seat) -> Lead {
        Lead {
            conversation: seat.conversation,
            agent: seat.agent,
            place: seat.place.clone(),
            over: seat.open.is_none(),
        }
    }
}

async fn moved_in(host: Host, hours: Hours) -> Result<Moved, Error> {
    let Hours { agent, from, to } = hours;
    let rows = host.query_all(|page| harness_contract::ask::UsageThreadHours {
        agent,
        from,
        to,
        page,
    });
    let mut moved = Moved::new();
    for row in rows.await? {
        let hours = moved.entry(row.conversation).or_default();
        *hours.entry(row.hour).or_default() += row.summed.calls;
    }
    Ok(moved)
}

async fn due(
    host: Host,
    chain: String,
    account: u64,
    whose: Option<u64>,
) -> Result<BTreeSet<u64>, Error> {
    let of = PanelsFor {
        account,
        rows: u8::MAX,
    };
    let waiting = host.query(notifications_trait::ask::Asks { of }).await?;
    let waiting = waiting.into_iter().filter_map(|(_, row)| row.read());
    let links: Vec<String> = waiting
        .filter_map(|row| ducklink::on_chain(&chain, &row.link?))
        .collect();
    let there = working_view::there(host, links).await?;
    let there = there.into_values().flatten();
    let its = there.filter(|row| whose.is_none_or(|agent| agent == row.agent));
    Ok(its.map(|row| row.conversation).collect())
}

async fn block(host: Host, conversations: Vec<u64>) -> Result<Seats, Error> {
    let places = host.query_all(|page| harness_contract::ask::OpenedAt {
        conversations: conversations.clone(),
        page,
    });
    let moved = host.query_all(|page| harness_contract::ask::StandingOf {
        conversations: conversations.clone(),
        page,
    });
    let links = host.query_all(|page| harness_contract::ask::LinksOf {
        conversations: conversations.clone(),
        page,
    });
    let sessions = crate::read::open_sessions(&host, &conversations);
    let (places, moved, links, open) = futures::try_join!(places, moved, links, sessions)?;
    let mut links: BTreeMap<u64, String> = links.into_iter().collect();
    let mut seated: BTreeMap<_, _> = moved
        .into_iter()
        .map(|row| {
            let session = open.get(&row.conversation);
            let hold = session.and_then(|row| row.waits_on.as_ref()).map(Hold::by);
            (
                row.conversation,
                OpenSeat {
                    last_time: row.last_time,
                    hold,
                },
            )
        })
        .collect();
    let seats = places.into_iter().map(|at| {
        let place = at.channel.and_then(|room| Place::at(&room, None).ok());
        let seat = Seat {
            conversation: at.conversation,
            agent: at.agent,
            about: About::of(place.as_ref(), at.conversation),
            place,
            link: links.remove(&at.conversation),
            hours: Hourly::new(),
            open: seated.remove(&at.conversation),
        };
        (at.conversation, seat)
    });
    Ok(seats.collect())
}

/// What a piece of work is named from: its lead, over or not, and where that is.
#[derive(Clone, Debug, PartialEq)]
struct ToName {
    conversation: u64,
    closed: bool,
    place: Option<Place>,
}

impl ToName {
    fn of(lead: &Lead) -> ToName {
        ToName {
            conversation: lead.conversation,
            closed: lead.over,
            place: lead.place.clone(),
        }
    }
}

async fn named(host: &Host, chain: &str, about: &About, work: &ToName) -> Result<Named, Error> {
    let thread = work.conversation;
    let topic = async {
        match about {
            About::Resource(_) => host.query(harness_contract::ask::Topic { thread }).await,
            About::Conversation(_) => Ok(None),
        }
    };
    let closed_at = async {
        match work.closed {
            true => host.query(harness_contract::ask::Thread { thread }).await,
            false => Ok(None),
        }
    };
    let opening = async {
        match (about, &work.place) {
            (About::Resource(_), Some(place)) => Opening::of(host, &place.whole()).await,
            (About::Conversation(_), Some(place)) => Opening::of(host, place).await,
            (_, None) => Ok(None),
        }
    };
    let (topic, closed_at, opening) = futures::try_join!(topic, closed_at, opening)?;
    let link = opening.as_ref().and_then(|opening| opening.link(chain));
    let title = opening.and_then(|opening| opening.title);
    Ok(Named {
        title: title.filter(|title| !title.trim().is_empty()),
        link,
        topic: topic.filter(|topic| !topic.trim().is_empty()),
        room: None,
        closed_at: closed_at.map(|row| row.last_time),
    })
}

async fn names(
    host: Host,
    chain: String,
    rooms: Rooms,
    works: BTreeMap<About, ToName>,
    mut held: BTreeMap<About, Named>,
) -> Result<BTreeMap<About, Named>, Error> {
    let places = works.values().filter_map(|work| work.place.clone());
    let called = name_rooms(&host, &rooms, places);
    let each = works.iter();
    let each = each.map(|(about, work)| named(&host, &chain, about, work));
    let (called, each) = futures::join!(called, futures::future::join_all(each));
    let called = called.unwrap_or_default();
    let read = works.iter().zip(each).map(|((about, work), read)| {
        let named = read.ok().or_else(|| held.remove(about)).unwrap_or_default();
        let room = work.place.clone().and_then(room_of);
        let room = room.and_then(|id| called.get(&id).cloned());
        (about.clone(), Named { room, ..named })
    });
    Ok(read.collect())
}

pub(crate) fn is_a_person(account: u64, names: &Names) -> bool {
    let kind = names.kind(&Principal::Account(account));
    matches!(kind, Some(identity_role::Kind::User))
}

fn holds_a_person(hold: &Hold, names: &Names) -> bool {
    let mut accounts = hold.accounts().into_iter();
    accounts.any(|account| is_a_person(account, names))
}

/// Whether the newest work the agent's calls started waits for a person. The part that asks is drawn
/// again as whom it waits for moves.
pub(crate) fn waits_for_a_person(
    card: &Card,
    names: &Names,
    whose_move: &Entity<Standings>,
) -> bool {
    let newest = card.under_way.newest.as_ref();
    let Some(link) = newest.and_then(|work| work.about.clone()) else {
        return false;
    };
    let on = whose_move.tells(move |standings| match &standings.answer(&link)?.stage {
        Stage::Waiting { on } => Some(on.clone()),
        Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. } => None,
    });
    on.is_some_and(|on| holds_a_person(&Hold::by(&on), names))
}

pub(crate) fn shelf(stands: &Stands, names: &Names, me: Option<u64>) -> Shelf {
    let is_on_the_reader = |hold: &Hold| me.is_some_and(|me| hold.is_on(me));
    match (stands.outcome(), stands) {
        (Outcome::Failed, _) => Shelf::Failing,
        (Outcome::Finished, _) => Shelf::Finished,
        (Outcome::Open, Stands::Again(_)) => Shelf::Again,
        (Outcome::Open, Stands::Held(hold)) if is_on_the_reader(hold) => Shelf::Yours,
        (Outcome::Open, Stands::Held(hold)) if holds_a_person(hold, names) => Shelf::Held,
        (Outcome::Open, Stands::Working) => Shelf::Working,
        (Outcome::Open, _) => Shelf::Waiting,
    }
}

pub(crate) fn stood(
    seats: &[&Seat],
    at_work: &BTreeSet<u64>,
    failing: &BTreeMap<u64, Stands>,
    owner: Option<&Standing>,
) -> (Stands, Option<usize>) {
    let failed = seats.iter().enumerate();
    let failed = failed.filter_map(|(at, seat)| Some((at, failing.get(&seat.conversation)?)));
    let failed = failed.min_by_key(|(_, stands)| stands.outcome() != Outcome::Failed);
    if let Some((at, stands)) = failed {
        return (stands.clone(), Some(at));
    }
    let works = seats
        .iter()
        .position(|seat| at_work.contains(&seat.conversation));
    if works.is_some() {
        return (Stands::Working, works);
    }
    let wait = seats.iter().enumerate().find_map(|(at, seat)| {
        let open = seat.open.as_ref()?;
        Some((open.hold.clone()?, at, Some(open.last_time)))
    });
    let Some((stood, lead)) = working_view::Stood::at_rest(owner, true, wait) else {
        return (Stands::Answered, None);
    };
    let result = match stood.stands {
        working_view::Stands::Held(hold) => Stands::Held(hold),
        working_view::Stands::Stopped => Stands::Stopped,
        working_view::Stands::Said { word, tone } => {
            let finished = owner.is_some_and(|owner| owner.stage.is_over());
            let ink = match (tone, finished) {
                (Tone::Quiet, true) => Tone::Good,
                _ => tone,
            };
            Stands::Said(word, ink)
        }
        working_view::Stands::Working { .. } => Stands::Working,
    };
    (result, lead)
}

fn at_work_among<'a>(cards: impl Iterator<Item = &'a Card>) -> BTreeSet<u64> {
    let at_work = cards.flat_map(|card| &card.at_work);
    at_work.map(|one| one.now.conversation).collect()
}

impl State {
    pub(crate) fn everyones(rooms: Rooms) -> State {
        State {
            rooms,
            ..State::default()
        }
    }

    pub(crate) fn is_of(&self, agent: u64) -> bool {
        self.whose == Some(agent)
    }

    pub(crate) fn of_one(agent: u64, everyones: &State, day: Told<day::State>) -> State {
        let mut its = State {
            whose: Some(agent),
            due_to: everyones.due_to,
            day,
            chain: everyones.chain.clone(),
            rooms: everyones.rooms.clone(),
            ..State::default()
        };
        its.take_what_is_read(agent, everyones);
        its
    }

    fn take_what_is_read(&mut self, agent: u64, everyones: &State) {
        let hours = everyones.hours.iter();
        let hours = hours.filter(|(hours, _)| hours.agent == agent);
        self.hours = hours
            .map(|(hours, part)| (*hours, Slot::from(part.read.clone())))
            .collect();
        let moved = self.hours.values().flat_map(|part| &part.read);
        self.restless = moved.flat_map(BTreeMap::keys).copied().collect();
        for (at, block) in &everyones.blocks {
            let block = block.of_one(agent);
            if let Some(seats) = &block.seats.read {
                self.pieces.seated(&Seats::new(), seats);
                self.blocks.insert(*at, block);
            }
        }
        let due: Option<BTreeSet<u64>> = everyones.due.read.as_ref().map(|due| {
            let due = due.iter().copied();
            due.filter(|conversation| self.seat(*conversation).is_some())
                .collect()
        });
        self.due = Slot::from(due);
        let pieces = self.pieces.of.keys();
        self.owners = pieces
            .filter_map(|about| Some((about.clone(), everyones.owners.get(about)?.clone())))
            .collect();
        if let Some(names) = everyones.names.ready() {
            let mut names = names.clone();
            names.retain(|about, _| self.pieces.of.contains_key(about));
            self.names = Reread::from(Loadable::Ready(names));
        }
    }

    pub(crate) fn named(&self, about: &About) -> Option<&Named> {
        self.names.ready()?.get(about)
    }

    pub(crate) fn opened_as(&mut self, about: About, title: Option<String>) {
        self.opened_as = title.map(|title| (about, title));
    }

    pub(crate) fn title(&self, about: &About) -> Option<&str> {
        let named = self.named(about);
        let named = named.and_then(|named| named.title.as_deref());
        let opened_as = self.opened_as.as_ref().filter(|(of, _)| of == about);
        named.or(opened_as.map(|(_, title)| title.as_str()))
    }

    pub(crate) fn given(&self, about: &About) -> Option<&Given> {
        match about {
            About::Conversation(conversation) => self.given.get(conversation),
            About::Resource(_) => None,
        }
    }

    pub(crate) fn tells_the_name_of(&self, about: &About) -> bool {
        self.wanted.contains_key(about)
    }

    pub(crate) fn is_to_be_titled(&self, about: &About) -> bool {
        let is_reading = match &*self.names {
            Loadable::Idle | Loadable::Loading(_) | Loadable::Reloading(..) => true,
            Loadable::Ready(_) | Loadable::Failed(_) => false,
        };
        is_reading && self.named(about).is_none() && self.title(about).is_none()
    }

    pub(crate) fn is_any_to_be_titled(&self) -> bool {
        let mut resources =
            (self.wanted.keys()).filter(|about| matches!(about, About::Resource(_)));
        resources.any(|about| self.is_to_be_titled(about))
    }

    pub(crate) fn called_by_their_asks(&self) -> BTreeSet<u64> {
        let called = self.wanted.keys().filter_map(|about| match about {
            About::Conversation(conversation) => Some(*conversation),
            About::Resource(_) => None,
        });
        called.collect()
    }

    pub(crate) fn is_given(&mut self, given: BTreeMap<u64, Given>, cx: &mut Context<Self>) {
        if self.given != given {
            self.given = given;
            cx.notify();
        }
    }

    fn seat(&self, conversation: u64) -> Option<&Seat> {
        let block = self.blocks.get(&Block::of(conversation))?;
        block.seats.read.as_ref()?.get(&conversation)
    }

    pub(crate) fn seats(&self) -> impl Iterator<Item = &Seat> {
        let read = self.blocks.values().flat_map(|block| &block.seats.read);
        read.flat_map(BTreeMap::values)
    }

    pub(crate) fn is_at_work(&self, conversation: u64) -> bool {
        let day = self.asked.as_ref();
        day.is_some_and(|day| day.working.contains(&conversation))
    }

    /// The conversations of one piece of work, the newest first.
    pub(crate) fn seats_at(&self, about: &About) -> impl Iterator<Item = &Seat> {
        let of = self.pieces.of.get(about).into_iter();
        of.flat_map(|of| of.iter().rev())
            .filter_map(move |conversation| self.seat(*conversation))
    }

    pub(crate) fn failed_at(&self, conversation: u64) -> Option<u64> {
        let failed_at = &self.basis.as_ref()?.failed_at;
        failed_at.get(&conversation).copied()
    }

    /// How the piece of work stands where it is laid, or by these conversations of it.
    pub(crate) fn led(&self, about: &About, seats: &[&Seat]) -> Option<(Lead, Stands)> {
        if let Some((_, work)) = self.shelves.get(about) {
            return Some((work.lead.clone(), work.stands.clone()));
        }
        self.stood_by(about, seats, self.basis.as_ref()?)
    }

    fn stood_by(&self, about: &About, seats: &[&Seat], basis: &Basis) -> Option<(Lead, Stands)> {
        let owner = self.owners.get(about);
        let said = owner.and_then(Option::as_ref);
        let (stands, whose) = stood(seats, &basis.at_work, &basis.failing, said);
        let says_itself = matches!(
            stands,
            Stands::Working | Stands::Failing(_) | Stands::Again(_)
        );
        if owner.is_none() && !says_itself {
            return None;
        }
        let lead = seats.get(whose.unwrap_or_default())?;
        Some((Lead::of(lead), stands))
    }

    fn is_in(&self) -> bool {
        let is_due_known = self.due_to.is_none() || self.due.is_heard();
        let is_the_day = self.hours.values().all(|part| part.read.is_some());
        self.asked.is_some() && is_due_known && is_the_day
    }

    fn stays(&self, conversation: u64) -> bool {
        let mut days = self.asked.iter();
        let mut due = self.due.read.iter();
        days.any(|day| day.failing.contains(&conversation))
            || due.any(|due| due.contains(&conversation))
    }

    fn is_whole(&self) -> bool {
        let mut blocks = self.blocks.values();
        self.is_in() && blocks.all(|block| block.seats.read.is_some())
    }

    fn hours_of(&self, conversations: BTreeSet<u64>) -> Moved {
        let asked = self.asked.as_ref();
        let working = |conversation: &u64| {
            let day = asked.filter(|day| day.working.contains(conversation));
            Hourly::from_iter(day.map(|day| (day.to - HOUR, 0)))
        };
        let conversations = conversations.into_iter();
        let mut of: Moved = conversations.map(|one| (one, working(&one))).collect();
        for moved in self.hours.values().filter_map(|part| part.read.as_ref()) {
            match of.len() < moved.len() {
                true => {
                    for (conversation, hours) in &mut of {
                        hours.extend(moved.get(conversation).into_iter().flatten());
                    }
                }
                false => {
                    for (conversation, more) in moved {
                        if let Some(hours) = of.get_mut(conversation) {
                            hours.extend(more);
                        }
                    }
                }
            }
        }
        of
    }

    fn open(&mut self) {
        if self.opened.ready().is_some() {
            return;
        }
        let hours = self.hours.values().map(|part| part.refused.as_ref());
        let blocks = self.blocks.values();
        let blocks = blocks.map(|block| block.seats.refused.as_ref());
        let refused = hours.chain(blocks).flatten().next();
        let all_read = self.is_whole() && self.owners.len() == self.pieces.of.len();
        self.opened = match (all_read, refused) {
            (true, _) => Loadable::Ready(()),
            (false, Some(refusal)) => Loadable::Failed(refusal.clone()),
            (false, None) => Loadable::Idle,
        };
    }

    fn people(&self, names: &Names) -> BTreeSet<u64> {
        let awaited = self.shelves.awaited();
        awaited
            .filter(|account| is_a_person(*account, names))
            .collect()
    }

    fn basis(&self, page: Page, around: &Around<'_>) -> Basis {
        let listed = |card: &&Card| card.setup.standing != identity_role::Standing::Revoked;
        let failing = around.cards(self.whose).filter(listed);
        let failing: Vec<&Failing> = failing.flat_map(|card| &card.failing).collect();
        let named = self.names.ready().into_iter().flatten();
        let closed = named.filter_map(|(about, named)| Some((about.clone(), named.closed_at?)));
        let due = self.due.read.clone();
        Basis {
            page,
            is_laid: around.look == Look::Work && self.opened.ready().is_some(),
            from: self.asked.as_ref().map_or(0, |day| day.from),
            listed: (around.cards(self.whose).filter(listed))
                .map(|card| card.setup.agent)
                .collect(),
            at_work: at_work_among(around.cards(self.whose)),
            failing: (failing.iter())
                .map(|failing| (failing.error.thread, failing.stands()))
                .collect(),
            failed_at: (failing.iter())
                .map(|failing| (failing.error.thread, failing.error.time))
                .collect(),
            due: due.unwrap_or_default(),
            me: around.me,
            people: self.people(around.names),
            closed: closed.collect(),
        }
    }

    /// Asks of the link each piece that moved has now, and hears the owner of those pieces alone: what
    /// an owner says otherwise of another is heard as it lands.
    fn hear_the_owners(&mut self, cx: &mut Context<Self>) {
        let moved = self.pieces.moved.clone();
        for about in &moved {
            let link = self.link(about).map(str::to_owned);
            self.links_moved |= self.links.put(about, link);
        }
        self.follow_links(cx);
        self.hear_the_owners_of(moved);
    }

    fn follow_links(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.links_moved) {
            return;
        }
        let links: Vec<String> = self.links.pieces.keys().cloned().collect();
        let limit = PageRequest::default().limit();
        let of: fn(&mut Self) -> &mut Standings = |work| &mut work.standings;
        let then = Self::owners_landed;
        self.standings
            .show_then(&self.chain, links, limit, cx, of, then);
    }

    fn owners_landed(&mut self, links: Vec<String>, cx: &mut Context<Self>) {
        let pieces = links.iter().filter_map(|link| self.links.pieces.get(link));
        let pieces = pieces.flatten().cloned().collect();
        self.hear_the_owners_of(pieces);
        if !self.pieces.moved.is_empty() {
            cx.emit(Landed);
        }
    }

    fn hear_the_owners_of(&mut self, pieces: BTreeSet<About>) {
        for about in pieces {
            let said = self.owner_of(&about);
            self.owner_says(about, said);
        }
    }

    fn owner_of(&self, about: &About) -> Option<Option<Standing>> {
        if !self.pieces.of.contains_key(about) {
            return None;
        }
        let said = match self.links.of.get(about) {
            Some(link) => self.standings.heard(link).map(Option::<&_>::cloned),
            None => Some(None),
        };
        said.or_else(|| self.owners.get(about).cloned())
    }

    fn owner_says(&mut self, about: About, said: Option<Option<Standing>>) {
        if self.owners.get(&about) == said.as_ref() {
            return;
        }
        self.pieces.moved.insert(about.clone());
        match said {
            Some(said) => self.owners.insert(about, said),
            None => self.owners.remove(&about),
        };
    }

    pub(crate) fn link(&self, about: &About) -> Option<&str> {
        let mut seats = self.seats_at(about);
        seats.find_map(|seat| seat.link.as_deref())
    }

    /// How the piece of work stands by what is read now, where any of it is on the page.
    fn stand(&self, about: &About, basis: &Basis, names: &Names, now: u64) -> Option<Work> {
        let since = now.saturating_sub(DAY + HOUR);
        let agent = basis.page.agent();
        let is_of_the_day =
            |seat: &Seat| seat.last_moved() >= since || basis.at_work.contains(&seat.conversation);
        let is_on_the_page = |seat: &&Seat| {
            let stays = basis.failing.contains_key(&seat.conversation)
                || basis.due.contains(&seat.conversation);
            let its = agent.is_none_or(|agent| agent == seat.agent);
            (stays || is_of_the_day(seat)) && its && basis.listed.contains(&seat.agent)
        };
        let seats: Vec<&Seat> = self.seats_at(about).filter(is_on_the_page).collect();
        let (lead, stands) = self.stood_by(about, &seats, basis)?;
        let shelf = shelf(&stands, names, basis.me);
        let stays = matches!(shelf, Shelf::Failing | Shelf::Again | Shelf::Yours);
        if !stays && !seats.iter().any(|seat| is_of_the_day(seat)) {
            return None;
        }
        let last = seats.iter().map(|seat| seat.last_moved()).max();
        let closed_at = basis.closed.get(about).copied();
        let all_closed = seats.iter().all(|seat| seat.open.is_none());
        let moved = closed_at.filter(|_| all_closed).or(last);
        let moved = moved.unwrap_or_default();
        let owner = self.owners.get(about).and_then(Option::as_ref);
        let began = owner.filter(|owner| matches!(owner.stage, Stage::Waiting { .. }));
        Some(Work {
            lead,
            shelf,
            stands,
            moved,
            since: began.map_or(moved, |owner| owner.since),
        })
    }

    /// The pieces that may stand otherwise by `basis` than they do on the shelves.
    fn moved_by(&mut self, basis: &Basis) -> BTreeSet<About> {
        let mut moved = std::mem::take(&mut self.pieces.moved);
        let Some(before) = self.basis.as_ref().filter(|before| basis.lays_over(before)) else {
            return self.pieces.of.keys().cloned().collect();
        };
        let at_work = before.at_work.symmetric_difference(&basis.at_work);
        let due = before.due.symmetric_difference(&basis.due);
        let conversations = at_work.chain(due);
        let conversations = conversations.chain(differing(&before.failing, &basis.failing));
        let seats = conversations.filter_map(|conversation| self.seat(*conversation));
        moved.extend(seats.map(|seat| seat.about.clone()));
        moved.extend(differing(&before.closed, &basis.closed).cloned());
        let people = before.people.symmetric_difference(&basis.people);
        moved.extend(people.flat_map(|account| self.shelves.awaiting(*account).cloned()));
        moved
    }

    fn lay(&mut self, mut basis: Basis, names: &Names, now: u64) {
        let lays_over = self
            .basis
            .as_ref()
            .is_some_and(|before| basis.lays_over(before));
        let moved = self.moved_by(&basis);
        if !lays_over {
            self.shelves = Shelves::default();
        }
        if basis.is_laid {
            for about in moved {
                let work = self.stand(&about, &basis, names, now);
                self.shelves.put(about, work);
            }
        }
        basis.people = self.people(names);
        self.basis = Some(basis);
    }

    fn is_everyones(&self) -> bool {
        self.page == Some(Page::Everyones)
    }

    fn rows(&self, shelf: Shelf) -> usize {
        self.shown
            .get(&shelf)
            .copied()
            .unwrap_or(match (shelf, self.is_everyones()) {
                (Shelf::Waiting, _) | (Shelf::Held | Shelf::Working, true) => 0,
                (Shelf::Failing | Shelf::Yours | Shelf::Again, true) => usize::MAX,
                (_, _) => DRAWN,
            })
    }

    fn drawn(&self) -> impl Iterator<Item = Top<'_>> {
        self.shelves
            .top(move |shelf| self.rows(shelf), self.hour_told())
    }

    fn hour_told(&self) -> Option<shelves::Told> {
        let (first, to) = self.span().filter(|_| self.is_everyones())?;
        let began = self.hour.filter(|began| (first..to).contains(began))?;
        Some(shelves::Told { began, first })
    }

    fn waited(&self) -> Vec<(u64, Vec<(&About, &Work)>)> {
        let people = self.basis.iter().flat_map(|basis| &basis.people);
        let people = people.filter(|_| self.is_everyones());
        let waited = people.map(|account| {
            let works = self.shelves.awaiting(*account);
            let works = works.filter_map(|about| self.shelves.get(about));
            let mut works: Vec<_> = works
                .filter(|(_, work)| work.shelf == Shelf::Held)
                .collect();
            works.sort_by_key(|(_, work)| work.since);
            (*account, works)
        });
        let mut waited: Vec<_> = waited.filter(|(_, works)| !works.is_empty()).collect();
        waited.sort_by_key(|(_, works)| usize::MAX - works.len());
        waited
    }

    fn others(&self) -> Vec<Waited> {
        let waited = self.waited().into_iter();
        let waited = waited.map(|(account, works)| Waited {
            account,
            count: works.len(),
            oldest: works.first().map(|(_, work)| work.since),
            rows: self.told_of.contains(&account).then(|| {
                let rows = works.iter();
                rows.map(|(about, work)| work.row(about)).collect()
            }),
        });
        waited.collect()
    }

    fn hours_at(&self) -> Vec<(u64, usize)> {
        let Some((from, to)) = self.span().filter(|_| self.is_everyones()) else {
            return Vec::new();
        };
        let hours = (from..to).step_by(HOUR as usize);
        hours
            .map(|began| (began, self.shelves.finished_in(began, from)))
            .collect()
    }

    fn shown_now(&self) -> Shows {
        let shelves = self.drawn().map(|top| Shelved {
            shelf: top.shelf,
            rows: (top.works.iter())
                .map(|(about, work)| work.row(about))
                .collect(),
            count: top.count,
            more: top.more,
        });
        Shows {
            landed: self.opened.ready().is_some(),
            refused: self.opened.failed().cloned(),
            shelves: shelves.collect(),
            others: self.others(),
            hours: self.hours_at(),
            hour: self.hour_told().map(|told| told.began),
        }
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let shows = self.shown_now();
        if self.shows != shows {
            self.shows = shows;
            cx.notify();
        }
    }

    /// Counts the day of the agent whose page stands. Says whether it draws other pieces of work, or
    /// the same ones standing otherwise.
    fn count_the_day(&self, cx: &mut Context<Self>) -> bool {
        let Some(drawn) = &self.day else {
            return false;
        };
        let agent = self.agent();
        let kept = drawn.update(cx, |drawn, cx| drawn.turn_to(agent, cx));
        let day = agent.and_then(|agent| self.day_of(agent, kept));
        drawn.update(cx, |drawn, cx| drawn.counted(day, cx))
    }

    /// Counts it by answers no shelf is laid again for, or as another hour of it is kept.
    pub(crate) fn recount(&mut self, cx: &mut Context<Self>) {
        if self.count_the_day(cx) {
            self.follow_names(cx);
            cx.emit(Landed);
        }
    }

    fn drawn_rows(&self) -> impl Iterator<Item = &Row> {
        let rows = self.shows.shelves.iter().flat_map(|shelved| &shelved.rows);
        let of_others = self.shows.others.iter().flat_map(|waited| &waited.rows);
        rows.chain(of_others.flatten())
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = &Hold> {
        self.drawn_rows().filter_map(|row| row.stands.hold())
    }

    pub(crate) fn about(&self, conversation: u64) -> About {
        let seat = self.seat(conversation);
        seat.map_or(About::Conversation(conversation), |seat| seat.about.clone())
    }

    /// The conversations the finished rows are drawn by: what came of each is its last answer.
    pub(crate) fn finished(&self) -> Vec<u64> {
        let finished = self.shows.shelves.iter();
        let finished = finished.filter(|shelved| shelved.shelf == Shelf::Finished);
        let rows = finished.flat_map(|shelved| &shelved.rows);
        rows.map(|row| row.lead.conversation).collect()
    }

    pub(crate) fn drawn_things(&self) -> (BTreeSet<String>, Vec<u64>) {
        let links = self
            .drawn_rows()
            .filter_map(|row| self.link(&row.about))
            .map(str::to_owned)
            .collect();
        let working = self
            .drawn_rows()
            .filter(|row| row.stands == Stands::Working)
            .map(|row| row.lead.conversation)
            .collect();
        (links, working)
    }

    /// The piece of work whose page is open.
    fn at_hand(&self) -> Option<About> {
        match &self.page {
            Some(Page::Subject(opened)) => opened.as_deref().map(About::of_key),
            _ => None,
        }
    }

    fn to_name(&self) -> BTreeMap<About, ToName> {
        let mut wanted = self.wanted.clone();
        wanted.retain(|about, _| self.pieces.of.contains_key(about));
        let day = self.day.as_ref().map(Entity::get);
        let of_the_day = day.iter().flat_map(|day| day.rows());
        wanted.extend(of_the_day.map(|row| (row.about.clone(), ToName::of(&row.lead))));
        for (about, to_name) in &mut wanted {
            if let Some((_, work)) = self.shelves.get(about) {
                *to_name = ToName::of(&work.lead);
            }
        }
        let at_hand = self.at_hand();
        let at_hand = at_hand.iter().filter_map(|about| self.shelves.get(about));
        let of_others = self.waited().into_iter();
        let of_others = of_others.filter(|(account, _)| self.told_of.contains(account));
        let of_others = of_others.flat_map(|(_, works)| works);
        let shown = self.drawn().flat_map(|top| top.works);
        let shown = shown.chain(of_others).chain(at_hand);
        wanted.extend(shown.map(|(about, work)| (about.clone(), ToName::of(&work.lead))));
        wanted
    }

    pub(crate) fn span(&self) -> Option<(u64, u64)> {
        let asked = self.asked.as_ref()?;
        Some((asked.from, asked.to))
    }

    pub(crate) fn agent(&self) -> Option<u64> {
        self.page.as_ref()?.agent()
    }

    fn rest(&mut self, cx: &mut Context<Self>) {
        if self.page.take().is_none() {
            return;
        }
        if let Some(day) = self.asked.take() {
            self.restless.extend(day.named());
        }
        self.due.follows = None;
        self.basis = None;
        self.count_the_day(cx);
        for part in self.hours.values_mut() {
            part.follows = None;
        }
        for block in self.blocks.values_mut() {
            block.seats.follows = None;
        }
        let of: fn(&mut Self) -> &mut Standings = |work| &mut work.standings;
        self.standings.show(&self.chain, Vec::new(), 1, cx, of);
        self.links_moved = true;
        self.wanted.clear();
        self.names.rest();
    }

    /// Lays the page that stands over what is read by now, and reads what it lacks: nothing is laid
    /// again while nothing it is laid from moved, and nothing at all before the whole day is read.
    fn follow(&mut self, page: Page, around: &Around<'_>, cx: &mut Context<Self>) {
        if self.chain != around.chain {
            self.chain = around.chain.to_owned();
            self.links_moved = true;
            self.pieces.moved.extend(self.pieces.of.keys().cloned());
        }
        self.read_what_is_due(around.me, cx);
        self.read_the_day(around, cx);
        let is_awaited = self.opened.ready().is_none() && !self.is_whole();
        if is_awaited {
            return self.await_the_day(page, cx);
        }
        self.hear_the_owners(cx);
        let is_stale = std::mem::take(&mut self.is_stale) || !self.pieces.moved.is_empty();
        if is_stale {
            self.open();
        }
        let basis = self.basis(page.clone(), around);
        self.page = Some(page);
        if !is_stale && self.basis.as_ref() == Some(&basis) {
            return;
        }
        self.lay(basis, around.names, around.tip);
        self.show(cx);
        self.count_the_day(cx);
        self.follow_names(cx);
    }

    fn await_the_day(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = Some(page);
        self.open();
        self.show(cx);
        self.count_the_day(cx);
    }

    /// Says whether the roster or the clock named another day. Which parts a day has says as much of
    /// whether it is in as their answers do: one in which no agent moved has none, and is in at once.
    fn read_the_day(&mut self, around: &Around<'_>, cx: &mut Context<Self>) -> bool {
        let day = Day::of(self.whose, around);
        let due = day.is_some() && day != self.asked;
        if due {
            let before = std::mem::replace(&mut self.asked, day);
            let days = before.iter().chain(&self.asked);
            self.restless.extend(days.flat_map(Day::named));
            self.is_stale = true;
            self.ask_the_day(cx);
        }
        due
    }

    fn ticked(&mut self, around: &Around<'_>, cx: &mut Context<Self>) {
        if self.page.is_none() {
            return;
        }
        if self.read_the_day(around, cx) {
            cx.emit(Landed);
        }
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if !self.due.stands() {
            self.ask_what_is_due(cx);
        }
        self.ask_the_day(cx);
        cx.emit(Landed);
    }

    fn read_what_is_due(&mut self, me: Option<u64>, cx: &mut Context<Self>) {
        if self.due_to != me {
            let due = std::mem::take(&mut self.due).read;
            self.restless.extend(due.into_iter().flatten());
            self.due_to = me;
            self.is_stale = true;
        }
        if self.due.follows.is_none() {
            self.ask_what_is_due(cx);
        }
    }

    fn ask_what_is_due(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.due_to else {
            return;
        };
        let whose = self.whose;
        self.due.follows = Some(cx.keep(
            move |work: &mut Self, reading| due(reading.host(), work.chain.clone(), me, whose),
            |work, read, cx| {
                if work.due_landed(read) {
                    work.follow_blocks(cx);
                    cx.emit(Landed);
                }
            },
        ));
    }

    fn due_landed(&mut self, read: Result<BTreeSet<u64>, Error>) -> bool {
        if let Ok(after) = &read {
            let before = self.due.read.as_ref();
            let before = before.unwrap_or(const { &BTreeSet::new() });
            self.restless.extend(before.symmetric_difference(after));
        }
        let moved = self.due.land(read);
        self.is_stale |= moved;
        moved
    }

    /// Asks for each part of the day that nothing stands for.
    fn ask_the_day(&mut self, cx: &mut Context<Self>) {
        let Some(parts) = self.asked.as_ref().map(Day::parts) else {
            return;
        };
        for (_, part) in self.hours.extract_if(.., |hours, _| !parts.contains(hours)) {
            self.restless
                .extend(part.read.iter().flat_map(BTreeMap::keys));
        }
        for hours in parts {
            let part = self.hours.entry(hours).or_default();
            if part.stands() {
                continue;
            }
            part.follows = Some(cx.keep(
                move |_: &mut Self, reading| moved_in(reading.host(), hours),
                move |work, read, cx| match work.hours_landed(hours, read) {
                    Otherwise::Nothing => {}
                    Otherwise::Calls => {
                        work.follow_blocks(cx);
                        if work.agent() == Some(hours.agent) {
                            work.recount(cx);
                        }
                    }
                    Otherwise::Hours => {
                        work.follow_blocks(cx);
                        cx.emit(Landed);
                    }
                },
            ));
        }
        self.follow_blocks(cx);
    }

    fn hours_landed(&mut self, hours: Hours, read: Result<Moved, Error>) -> Otherwise {
        let Some(part) = self.hours.get_mut(&hours) else {
            return Otherwise::Nothing;
        };
        let was_read = part.read.is_some() && part.refused.is_none();
        let mut is_of_the_same_hours = was_read && read.is_ok();
        if let Ok(after) = &read {
            let before = part.read.as_ref();
            let before = before.unwrap_or(const { &Moved::new() });
            for conversation in differing(before, after) {
                let (was, is) = (before.get(conversation), after.get(conversation));
                is_of_the_same_hours &= same_hours(was, is);
                self.restless.insert(*conversation);
            }
        }
        match (part.land(read), is_of_the_same_hours) {
            (false, _) => Otherwise::Nothing,
            (true, true) => Otherwise::Calls,
            (true, false) => {
                self.is_stale = true;
                Otherwise::Hours
            }
        }
    }

    /// Dates each conversation that moved, and says which blocks are of others by it.
    fn date(&mut self) -> BTreeSet<u64> {
        let mut otherwise = BTreeSet::new();
        let restless = std::mem::take(&mut self.restless);
        for (conversation, hours) in self.hours_of(restless) {
            let stays = self.stays(conversation);
            let at = Block::of(conversation);
            let block = self.blocks.entry(at).or_default();
            let seats = block.seats.read.as_mut();
            let seat = seats.and_then(|seats| seats.get_mut(&conversation));
            if let Some(seat) = seat.filter(|seat| seat.hours != hours) {
                if !same_hours(Some(&seat.hours), Some(&hours)) {
                    self.pieces.moved.insert(seat.about.clone());
                }
                seat.hours = hours.clone();
            }
            if block.date(conversation, hours, stays) {
                otherwise.insert(at);
            }
        }
        for (_, block) in self
            .blocks
            .extract_if(.., |_, block| block.moved.is_empty())
        {
            let left = block.seats.read.unwrap_or_default();
            self.pieces.seated(&left, &Seats::new());
        }
        otherwise
    }

    /// Asks each block of others than it was asked of, and each that nothing stands for.
    fn follow_blocks(&mut self, cx: &mut Context<Self>) {
        if !self.is_in() {
            return;
        }
        let otherwise = self.date();
        for (at, block) in &mut self.blocks {
            let at = *at;
            if block.seats.stands() && !otherwise.contains(&at) {
                continue;
            }
            let conversations: Vec<u64> = block.moved.keys().copied().collect();
            block.seats.follows = Some(cx.keep(
                move |_: &mut Self, reading| self::block(reading.host(), conversations.clone()),
                move |work, read, cx| {
                    if work.block_landed(at, read) {
                        cx.emit(Landed);
                    }
                },
            ));
        }
    }

    fn block_landed(&mut self, at: u64, read: Result<Seats, Error>) -> bool {
        let Some(block) = self.blocks.get_mut(&at) else {
            return false;
        };
        let read = read.map(|seats| block.dated(seats));
        if let Ok(after) = &read {
            let before = block.seats.read.as_ref();
            let before = before.unwrap_or(const { &Seats::new() });
            self.pieces.seated(before, after);
        }
        let moved = block.seats.land(read);
        self.is_stale |= moved;
        moved
    }

    fn follow_names(&mut self, cx: &mut Context<Self>) {
        let wanted = self.to_name();
        if wanted != self.wanted {
            self.wanted = wanted;
            self.read_names(cx);
        }
    }

    fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |work| &mut work.names,
            |work, reading| {
                let held = work.names.ready().cloned().unwrap_or_default();
                names(
                    reading.host(),
                    work.chain.clone(),
                    work.rooms.clone(),
                    work.wanted.clone(),
                    held,
                )
            },
            Self::read_names,
            |work, _| work.is_stale = true,
        );
    }

    fn asked_for(&mut self, cx: &mut Context<Self>) {
        self.is_stale = true;
        self.shows = self.shown_now();
        cx.notify();
    }

    fn more(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        let rows = self.rows(shelf);
        self.shown.insert(shelf, rows + MORE);
        self.asked_for(cx);
    }

    pub(crate) fn unfold(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        let rows = match self.rows(shelf) {
            0 => MORE,
            _ => 0,
        };
        self.shown.insert(shelf, rows);
        self.asked_for(cx);
    }

    pub(crate) fn tell_of(&mut self, person: u64, cx: &mut Context<Self>) {
        if !self.told_of.remove(&person) {
            self.told_of.insert(person);
        }
        self.asked_for(cx);
    }

    pub(crate) fn tell_the_hour(&mut self, began: Option<u64>, cx: &mut Context<Self>) {
        if self.hour != began {
            self.hour = began;
            self.shown.remove(&Shelf::Finished);
            self.asked_for(cx);
        }
    }

    fn told(&self, look: Look) -> Vec<&Seat> {
        if self.opened.ready().is_none() {
            return Vec::new();
        }
        let mut told: Vec<&Seat> = match (&self.page, look) {
            (Some(Page::Agents(agent)), Look::Activity) => (self.seats())
                .filter(|seat| seat.agent == *agent && !seat.hours.is_empty())
                .collect(),
            (Some(Page::Subject(Some(subject))), _) => {
                self.seats_at(&About::of_key(subject)).collect()
            }
            _ => return Vec::new(),
        };
        told.sort_by_key(|seat| u64::MAX - seat.last_moved());
        told.truncate(crate::record::RUNS);
        told
    }

    pub(crate) fn recorded(&self, look: Look) -> Vec<u64> {
        let told = self.told(look).into_iter();
        told.map(|seat| seat.conversation).collect()
    }
}

impl Agents {
    pub(crate) fn work_page(&self) -> Option<Page> {
        match self.active_screen() {
            Screen::Work => Some(Page::Everyones),
            Screen::Subject => Some(Page::Subject(self.subject.clone())),
            Screen::Usage(_) if self.subject.is_some() => Some(Page::Subject(self.subject.clone())),
            Screen::Agent(agent) if self.look != Look::Log => {
                self.has_record(agent).then_some(Page::Agents(agent))
            }
            _ => None,
        }
    }

    fn around_the_work<R>(&self, act: impl FnOnce(&Around<'_>) -> R) -> Option<R> {
        let roll = self.roll();
        let around = Around {
            roster: roll.roster.ready()?,
            names: self.accounts.names(),
            chain: &self.chain,
            me: self.me,
            look: self.look,
            tip: self.now,
        };
        Some(act(&around))
    }

    pub(crate) fn settle_work(&mut self, cx: &mut Context<Self>) {
        if self.screen.is_a_tab() {
            tell(&self.day, cx, |day, _| day.forget());
        }
        let page = self.work_page();
        let whose = page.as_ref().and_then(Page::agent);
        if let Some(agent) = whose {
            self.open_one_agents_work(agent, cx);
        }
        let is_everyones = page.is_some() && whose.is_none();
        if !is_everyones {
            tell(&self.work, cx, State::rest);
        }
        if let Some(one_agents_work) = self.one_agents_work.as_ref().filter(|_| whose.is_none()) {
            one_agents_work.update(cx, State::rest);
        }
        let Some(page) = page else {
            return;
        };
        if self.usage().tab != Tab::Record {
            tell(&self.day, cx, day::State::let_go);
        }
        self.around_the_work(|around| {
            tell(self.work_shown(), cx, |work, cx| {
                work.follow(page, around, cx);
            });
        });
    }

    fn open_one_agents_work(&mut self, agent: u64, cx: &mut Context<Self>) {
        let open = self.one_agents_work.as_ref();
        let is_open = open.is_some_and(|work| work.get().is_of(agent));
        if is_open {
            return;
        }
        let its = State::of_one(agent, &self.everyones_work(), self.day.clone());
        self.one_agents_work = Some(Self::hear_the_work(its, cx));
    }

    pub(crate) fn hear_the_work(work: State, cx: &mut Context<Self>) -> Entity<State> {
        let work = cx.new(|_| work);
        cx.observe(&work, |view, _, cx| view.settle_soon(cx))
            .detach();
        Self::pays_as_it_lands(&work, cx);
        cx.subscribe(&work, |view, _, _: &Landed, cx| view.settle_soon(cx))
            .detach();
        work
    }

    pub(crate) fn work_ticked(&mut self, cx: &mut Context<Self>) {
        self.around_the_work(|around| {
            tell(self.work_shown(), cx, |work, cx| work.ticked(around, cx));
        });
    }

    pub(crate) fn work_shelf_more(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        tell(self.work_shown(), cx, |work, cx| work.more(shelf, cx));
    }
}

#[cfg(test)]
mod tests;
