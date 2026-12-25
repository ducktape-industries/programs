//! What the agents worked on over the last day: each conversation that moved, by the resource it is
//! about, where harness and that resource's program say it stands, and the names it is shown by, read
//! for the ones about to be drawn. `Shows` is all the page says of it: only a move of that draws.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{Asking, BoundConversation, PageRequest, Place};
use store::standings::{On, Stage, Standing, Tone};
use view::accounts::{Names, Principal};
use view::labels::Standings;
use view::prelude::*;
use working_view::Hold;

use crate::day;
use crate::places::Opening;
use crate::read::{Card, Rooms, Roster, name_rooms, page, room_of};
use crate::record::Given;
use crate::shelves::{Shelves, Top, Work, leave};
use crate::slot::Slot;
use crate::tokens::{HOUR, Range, window};
use crate::told::{Told, tell};
use crate::usage::{DAY, Tab};
use crate::waits::hold_of;
use crate::{Agents, Look, Screen};

pub(crate) const ROUTE: &str = "work";

pub(crate) const DRAWN: usize = 5;
pub(crate) const MORE: usize = 10;

/// What a conversation is about: the resource it is bound to, else, in a room or nowhere, itself.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum About {
    Resource(String),
    Conversation(u64),
}

impl About {
    fn of(place: Option<&Place>, conversation: u64) -> About {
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

/// One conversation that moved in the last day.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seat {
    pub conversation: u64,
    pub agent: u64,
    pub place: Option<Place>,
    pub about: About,
    pub hours: Hourly,
    pub open: Option<BoundConversation>,
}

impl Seat {
    pub(crate) fn is_asking(&self) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| open.asking != Asking::Idle)
    }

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

/// What the shelves rest on that is read elsewhere.
pub(crate) struct Around<'a> {
    pub roster: &'a Roster,
    pub names: &'a Names,
    pub chain: &'a str,
    pub look: Look,
    pub tip: u64,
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
    asking: BTreeSet<u64>,
    failing: BTreeMap<u64, String>,
    failed_at: BTreeMap<u64, u64>,
    /// Those a piece of work waits for who are persons.
    people: BTreeSet<u64>,
    /// What each piece of work's own program says of it.
    owners: BTreeMap<About, Standing>,
    /// When the conversation each piece is named from was over.
    closed: BTreeMap<About, u64>,
}

impl Basis {
    /// The agent whose work alone is on the shelves.
    fn agent(&self) -> Option<u64> {
        match self.page {
            Page::Agents(agent) => Some(agent),
            Page::Everyones | Page::Subject(_) => None,
        }
    }

    /// Whether every piece that stood on `before`'s shelves may stand on these.
    fn lays_over(&self, before: &Basis) -> bool {
        let is_the_day = self.is_laid && before.is_laid && self.from == before.from;
        is_the_day && self.agent() == before.agent() && self.listed == before.listed
    }
}

/// An hour or a block of the day answered: the shelves are laid once all that came with it is in.
pub(crate) struct Landed;

impl EventEmitter<Landed> for State {}

/// The day's work. `asked` is what its read took from the roster and the clock, which no answer says.
#[derive(Default)]
pub(crate) struct State {
    page: Option<Page>,
    hours: BTreeMap<Hours, Slot<Moved>>,
    blocks: BTreeMap<u64, Block>,
    /// The conversations whose hours may have moved since the blocks were asked.
    restless: BTreeSet<u64>,
    pieces: Pieces,
    pub opened: Loadable<()>,
    shelves: Shelves,
    basis: Option<Basis>,
    /// Whether an answer landed or the reader asked for more since the shelves were laid.
    is_stale: bool,
    pub shows: Shows,
    now: u64,
    asked: Option<Day>,
    pub names: Reread<BTreeMap<About, Named>>,
    /// What gave a conversation its work, by which one that is its own work is called.
    given: BTreeMap<u64, Given>,
    wanted: BTreeMap<About, ToName>,
    standings: Standings,
    shown: BTreeMap<Shelf, usize>,
    /// The day of the agent whose page stands, which draws apart from its shelves.
    day: Told<day::State>,
    chain: String,
    rooms: Rooms,
}

/// The agents that moved in the hours `[from, to)`, and the conversations asking now.
#[derive(Clone, Debug, PartialEq)]
struct Day {
    agents: Vec<u64>,
    working: BTreeSet<u64>,
    from: u64,
    to: u64,
}

impl Day {
    fn of(around: &Around<'_>) -> Option<Day> {
        let Around { roster, tip, .. } = *around;
        if tip == 0 {
            return None;
        }
        let (from, to) = window(tip, Range::Day);
        let moved = |card: &&Card| card.last_time.is_some_and(|last| last >= from);
        let moved = roster.cards().filter(moved);
        let mut agents: Vec<u64> = moved.map(|card| card.setup.agent).collect();
        agents.sort_unstable();
        Some(Day {
            agents,
            working: asking_of(roster),
            from,
            to,
        })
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

/// The conversations of neighbouring numbers that moved, and how each stands.
#[derive(Default)]
struct Block {
    moved: Moved,
    seats: Slot<Seats>,
}

impl Block {
    fn of(conversation: u64) -> u64 {
        conversation / PageRequest::default().limit()
    }

    fn dated(&self, mut seats: Seats) -> Seats {
        for seat in seats.values_mut() {
            let hours = self.moved.get(&seat.conversation);
            seat.hours = hours.cloned().unwrap_or_default();
        }
        seats
    }

    /// The conversation moved in these hours alone. Says whether the block is of others by it.
    fn date(&mut self, conversation: u64, hours: Hourly) -> bool {
        match hours.is_empty() {
            true => self.moved.remove(&conversation).is_some(),
            false => self.moved.insert(conversation, hours).is_none(),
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

/// What a thing worked on is called, and what the one who leads there says it is about.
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
    Failing,
    Held,
    Working,
    Finished,
    Waiting,
}

/// How a piece of work stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stands {
    /// This conversation of it is asking its model now.
    Working,
    /// Its model asks go unanswered, for this reason.
    Failing(String),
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
            Stands::Working | Stands::Held(_) | Stands::Stopped | Stands::Said(_, Tone::Quiet) => {
                Outcome::Open
            }
            Stands::Said(..) | Stands::Answered => Outcome::Finished,
        }
    }

    pub(crate) fn hold(&self) -> Option<&Hold> {
        match self {
            Stands::Held(hold) => Some(hold),
            _ => None,
        }
    }

    /// Not over, and nothing moves it until what it waits for does or its model answers.
    pub(crate) fn is_resting(&self) -> bool {
        matches!(self, Stands::Held(_) | Stands::Failing(_))
    }
}

/// All that is drawn of the day.
#[derive(Default, PartialEq)]
pub(crate) struct Shows {
    landed: bool,
    refused: Option<Error>,
    pub shelves: Vec<Shelved>,
}

/// A shelf as the page draws it: the rows it shows, and whether it holds more.
#[derive(PartialEq)]
pub(crate) struct Shelved {
    pub shelf: Shelf,
    pub rows: Vec<Row>,
    pub more: bool,
}

/// One piece of work as its row says it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub about: About,
    pub lead: Lead,
    pub stands: Stands,
    /// How long ago it moved, which one at work does not say.
    pub ago: Option<String>,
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
    let rows = host.query_all(|after| harness_contract::ask::UsageThreadHours {
        agent,
        from,
        to,
        page: page(after),
    });
    let mut moved = Moved::new();
    for row in rows.await? {
        let hours = moved.entry(row.conversation).or_default();
        *hours.entry(row.hour).or_default() += row.summed.calls;
    }
    Ok(moved)
}

async fn block(host: Host, conversations: Vec<u64>) -> Result<Seats, Error> {
    let places = host.query_all(|after| harness_contract::ask::ThreadPlaces {
        conversations: conversations.clone(),
        page: page(after),
    });
    let open = host.query_all(|after| harness_contract::ask::StandingOf {
        conversations: conversations.clone(),
        page: page(after),
    });
    let (places, open) = futures::try_join!(places, open)?;
    let open = open.into_iter();
    let mut open: BTreeMap<u64, BoundConversation> =
        open.map(|row| (row.conversation, row)).collect();
    let seats = places.into_iter().map(|at| {
        let place = at.channel.and_then(|room| Place::at(&room, None).ok());
        let seat = Seat {
            conversation: at.conversation,
            agent: at.agent,
            about: About::of(place.as_ref(), at.conversation),
            place,
            hours: Hourly::new(),
            open: open.remove(&at.conversation),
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
    let topic = match about {
        About::Resource(_) => host.query(harness_contract::ask::Topic { thread }).await?,
        About::Conversation(_) => None,
    };
    let closed_at = match work.closed {
        true => host.query(harness_contract::ask::Thread { thread }).await?,
        false => None,
    };
    let opening = match (about, &work.place) {
        (About::Resource(_), Some(place)) => Opening::of(host, &place.whole()).await?,
        (About::Conversation(_), Some(place)) => Opening::of(host, place).await?,
        (_, None) => None,
    };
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
    let read = works.iter().zip(each).filter_map(|((about, work), read)| {
        let named = read.ok().or_else(|| held.remove(about))?;
        let room = work.place.clone().and_then(room_of);
        let room = room.and_then(|id| called.get(&id).cloned());
        Some((about.clone(), Named { room, ..named }))
    });
    Ok(read.collect())
}

fn is_a_person(account: u64, names: &Names) -> bool {
    let kind = names.kind(&Principal::Account(account));
    matches!(kind, Some(identity_contract::Kind::User))
}

fn holds_a_person(hold: &Hold, names: &Names) -> bool {
    let mut accounts = hold.accounts().into_iter();
    accounts.any(|account| is_a_person(account, names))
}

pub(crate) fn waits_for_a_person(card: &Card, names: &Names, whose_move: &Standings) -> bool {
    let newest = card.under_way.newest.as_ref();
    let link = newest.and_then(|work| work.about.as_deref());
    let standing = link.and_then(|link| whose_move.answer(link));
    standing.is_some_and(|standing| match &standing.stage {
        Stage::Waiting { on } => holds_a_person(&Hold::by(on), names),
        Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. } => false,
    })
}

/// How a conversation of the agent rests before it is over, by its card alone.
pub(crate) fn resting(card: &Card, conversation: u64) -> Option<Stands> {
    let mut failing = card.failing.iter().map(|failing| &failing.error);
    let failing = failing.find(|error| error.thread == conversation);
    let newest = card.under_way.newest.as_ref();
    let held = newest.filter(|work| work.conversation == Some(conversation));
    let failing = failing.map(|error| Stands::Failing(error.text.clone()));
    failing.or_else(|| held.map(|work| Stands::Held(hold_of(work))))
}

pub(crate) fn shelf(stands: &Stands, names: &Names) -> Shelf {
    match (stands.outcome(), stands) {
        (Outcome::Failed, _) => Shelf::Failing,
        (Outcome::Finished, _) => Shelf::Finished,
        (Outcome::Open, Stands::Held(hold)) if holds_a_person(hold, names) => Shelf::Held,
        (Outcome::Open, Stands::Working) => Shelf::Working,
        (Outcome::Open, _) => Shelf::Waiting,
    }
}

pub(crate) fn stood(
    seats: &[&Seat],
    asking: &BTreeSet<u64>,
    failing: &BTreeMap<u64, String>,
    owner: Option<&Standing>,
    chain: &str,
) -> (Stands, Option<usize>) {
    let failed = seats.iter().enumerate().find_map(|(at, seat)| {
        let reason = failing.get(&seat.conversation)?;
        Some((at, reason))
    });
    if let Some((at, reason)) = failed {
        return (Stands::Failing(reason.clone()), Some(at));
    }
    let at_work = seats
        .iter()
        .position(|seat| asking.contains(&seat.conversation));
    if at_work.is_some() {
        return (Stands::Working, at_work);
    }
    let stage = owner.map(|owner| &owner.stage);
    if let Some(Stage::Over { word, tone }) = stage {
        let tone = match tone {
            Tone::Quiet => Tone::Good,
            tone => *tone,
        };
        return (Stands::Said(word.clone(), tone), None);
    }
    let wait = seats.iter().enumerate().find_map(|(at, seat)| {
        let wait = seat.open.as_ref()?.waiting.as_ref()?;
        Some((at, wait))
    });
    let of_the_work = match (stage, wait) {
        (
            Some(Stage::Waiting {
                on: on @ (On::Account(_) | On::Accounts(_)),
            }),
            _,
        ) => Stands::Held(Hold::by(on)),
        (_, Some((at, wait))) => return (Stands::Held(Hold::of(wait, chain)), Some(at)),
        (Some(Stage::Waiting { on }), None) => Stands::Held(Hold::by(on)),
        (Some(Stage::UnderWay), None) => Stands::Stopped,
        (Some(Stage::Unstarted { word }), None) => Stands::Said(word.clone(), Tone::Quiet),
        (Some(Stage::Over { .. }) | None, None) => Stands::Answered,
    };
    (of_the_work, None)
}

/// Every conversation asking now, in order.
fn asking_of(roster: &Roster) -> BTreeSet<u64> {
    roster
        .cards()
        .flat_map(|card| &card.asking)
        .filter(|said| said.thread.asking != Asking::Idle && !said.thread.closed)
        .map(|said| said.thread.id)
        .collect()
}

impl State {
    pub(crate) fn of(rooms: Rooms, day: Entity<day::State>) -> State {
        State {
            rooms,
            day: Some(day),
            ..State::default()
        }
    }

    pub(crate) fn named(&self, about: &About) -> Option<&Named> {
        self.names.ready()?.get(about)
    }

    pub(crate) fn given(&self, about: &About) -> Option<&Given> {
        match about {
            About::Conversation(conversation) => self.given.get(conversation),
            About::Resource(_) => None,
        }
    }

    /// The conversations that are called by what gave them their work, looked for in the day.
    pub(crate) fn called_by_their_asks(&self) -> (BTreeSet<u64>, u64) {
        let called = self.wanted.keys().filter_map(|about| match about {
            About::Conversation(conversation) => Some(*conversation),
            About::Resource(_) => None,
        });
        let since = self.span().map_or(0, |(from, _)| from);
        (called.collect(), since)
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
        let owner = basis.owners.get(about);
        let (stands, whose) = stood(seats, &basis.asking, &basis.failing, owner, &self.chain);
        let lead = seats.get(whose.unwrap_or_default())?;
        Some((Lead::of(lead), stands))
    }

    fn is_in(&self) -> bool {
        self.asked.is_some() && self.hours.values().all(|part| part.read.is_some())
    }

    /// The hours the conversation moved in, by every part of the day.
    fn hours_of(&self, conversation: u64) -> Hourly {
        let is_at_work = |day: &&Day| day.working.contains(&conversation);
        let now = self.asked.as_ref().filter(is_at_work);
        let now = now.map(|day| (day.to - HOUR, 0));
        let mut hours: Hourly = now.into_iter().collect();
        let parts = self.hours.values().filter_map(|part| part.read.as_ref());
        hours.extend(parts.filter_map(|moved| moved.get(&conversation)).flatten());
        hours
    }

    fn open(&mut self) {
        if self.opened.ready().is_some() {
            return;
        }
        let hours = self.hours.values().map(|part| part.refused.as_ref());
        let blocks = self.blocks.values();
        let blocks = blocks.map(|block| block.seats.refused.as_ref());
        let refused = hours.chain(blocks).flatten().next();
        let mut blocks = self.blocks.values();
        let all_read = self.is_in() && blocks.all(|block| block.seats.read.is_some());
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
        let listed = |card: &&Card| card.setup.standing != identity_contract::Standing::Revoked;
        let failing = around.roster.cards().filter(listed);
        let failing = failing.flat_map(|card| &card.failing);
        let failing: Vec<_> = failing.map(|failing| &failing.error).collect();
        let named = || self.names.ready().into_iter().flatten();
        let owners = named().filter_map(|(about, named)| {
            let standing = self.standings.answer(named.link.as_deref()?)?;
            Some((about.clone(), standing.clone()))
        });
        let closed = named().filter_map(|(about, named)| Some((about.clone(), named.closed_at?)));
        Basis {
            page,
            is_laid: around.look == Look::Work && self.opened.ready().is_some(),
            from: self.asked.as_ref().map_or(0, |day| day.from),
            listed: (around.roster.cards().filter(listed))
                .map(|card| card.setup.agent)
                .collect(),
            asking: asking_of(around.roster),
            failing: (failing.iter())
                .map(|error| (error.thread, error.text.clone()))
                .collect(),
            failed_at: (failing.iter())
                .map(|error| (error.thread, error.time))
                .collect(),
            people: self.people(around.names),
            owners: owners.collect(),
            closed: closed.collect(),
        }
    }

    /// How the piece of work stands by what is read now, where any of it is on the page.
    fn stand(&self, about: &About, basis: &Basis, names: &Names, now: u64) -> Option<Work> {
        let since = now.saturating_sub(DAY + HOUR);
        let agent = basis.agent();
        let is_on_the_page = |seat: &&Seat| {
            let recent = seat.last_moved() >= since || basis.asking.contains(&seat.conversation);
            let its = agent.is_none_or(|agent| agent == seat.agent);
            recent && its && basis.listed.contains(&seat.agent)
        };
        let seats: Vec<&Seat> = self.seats_at(about).filter(is_on_the_page).collect();
        let (lead, stands) = self.stood_by(about, &seats, basis)?;
        let last = seats.iter().map(|seat| seat.last_moved()).max();
        let closed_at = basis.closed.get(about).copied();
        let all_closed = seats.iter().all(|seat| seat.open.is_none());
        let moved = closed_at.filter(|_| all_closed).or(last);
        Some(Work {
            lead,
            shelf: shelf(&stands, names),
            stands,
            moved: moved.unwrap_or_default(),
        })
    }

    /// The pieces that may stand otherwise by `basis` than they do on the shelves.
    fn moved_by(&mut self, basis: &Basis) -> BTreeSet<About> {
        let mut moved = std::mem::take(&mut self.pieces.moved);
        let Some(before) = self.basis.as_ref().filter(|before| basis.lays_over(before)) else {
            return self.pieces.of.keys().cloned().collect();
        };
        let asking = before.asking.symmetric_difference(&basis.asking);
        let conversations = asking.chain(differing(&before.failing, &basis.failing));
        let seats = conversations.filter_map(|conversation| self.seat(*conversation));
        moved.extend(seats.map(|seat| seat.about.clone()));
        moved.extend(differing(&before.owners, &basis.owners).cloned());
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

    fn rows(&self, shelf: Shelf) -> usize {
        self.shown.get(&shelf).copied().unwrap_or(match shelf {
            Shelf::Waiting => 0,
            Shelf::Failing | Shelf::Held | Shelf::Working | Shelf::Finished => DRAWN,
        })
    }

    fn drawn(&self) -> impl Iterator<Item = Top<'_>> {
        self.shelves.top(move |shelf| self.rows(shelf))
    }

    fn shows_at(&self, now: u64) -> Shows {
        let shelves = self.drawn().map(|top| Shelved {
            shelf: top.shelf,
            rows: (top.works.iter())
                .map(|(about, work)| work.row(about, now))
                .collect(),
            more: top.more,
        });
        Shows {
            landed: self.opened.ready().is_some(),
            refused: self.opened.failed().cloned(),
            shelves: shelves.collect(),
        }
    }

    fn show(&mut self, now: u64, cx: &mut Context<Self>) {
        let shows = self.shows_at(now);
        if self.shows != shows {
            self.shows = shows;
            self.now = now;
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

    pub(crate) fn held(&self) -> impl Iterator<Item = &Hold> {
        let rows = self.shows.shelves.iter().flat_map(|shelved| &shelved.rows);
        rows.filter_map(|row| row.stands.hold())
    }

    /// The conversations the finished rows are drawn by: what came of each is its last answer.
    pub(crate) fn finished(&self) -> Vec<u64> {
        let finished = self.shows.shelves.iter();
        let finished = finished.filter(|shelved| shelved.shelf == Shelf::Finished);
        let rows = finished.flat_map(|shelved| &shelved.rows);
        rows.map(|row| row.lead.conversation).collect()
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
        let shown = self.drawn().flat_map(|top| top.works).chain(at_hand);
        wanted.extend(shown.map(|(about, work)| (about.clone(), ToName::of(&work.lead))));
        wanted
    }

    pub(crate) fn span(&self) -> Option<(u64, u64)> {
        let asked = self.asked.as_ref()?;
        Some((asked.from, asked.to))
    }

    pub(crate) fn agent(&self) -> Option<u64> {
        match self.page {
            Some(Page::Agents(agent)) => Some(agent),
            _ => None,
        }
    }

    fn rest(&mut self, cx: &mut Context<Self>) {
        if self.page.take().is_none() {
            return;
        }
        if let Some(day) = self.asked.take() {
            self.restless.extend(day.working);
        }
        self.basis = None;
        self.count_the_day(cx);
        for part in self.hours.values_mut() {
            part.follows = None;
        }
        for block in self.blocks.values_mut() {
            block.seats.follows = None;
        }
        self.wanted.clear();
        self.names.rest();
    }

    /// Lays the page that stands over what is read by now, and reads what it lacks: nothing is laid
    /// again while nothing it is laid from moved.
    fn follow(&mut self, page: Page, around: &Around<'_>, cx: &mut Context<Self>) {
        if self.chain != around.chain {
            self.chain = around.chain.to_owned();
        }
        self.read_the_day(around, cx);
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
        self.show(around.tip, cx);
        self.count_the_day(cx);
        self.follow_names(cx);
    }

    /// Says whether the roster or the clock named another day. Which parts a day has says as much of
    /// whether it is in as their answers do: one in which no agent moved has none, and is in at once.
    fn read_the_day(&mut self, around: &Around<'_>, cx: &mut Context<Self>) -> bool {
        let day = Day::of(around);
        let due = day.is_some() && day != self.asked;
        if due {
            let before = std::mem::replace(&mut self.asked, day);
            let days = before.iter().chain(&self.asked);
            self.restless.extend(days.flat_map(|day| &day.working));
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
        let mut rows = self.shows.shelves.iter().flat_map(|shelved| &shelved.rows);
        let is_due = rows.any(|row| {
            let work = self.shelves.get(&row.about);
            work.is_some_and(|(_, work)| row.ago != work.ago(around.tip))
        });
        if is_due {
            self.show(around.tip, cx);
        }
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        self.ask_the_day(cx);
        cx.emit(Landed);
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
        for conversation in std::mem::take(&mut self.restless) {
            let hours = self.hours_of(conversation);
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
            if block.date(conversation, hours) {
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
        let named = self.names.ready().into_iter().flatten();
        let things = named.filter(|(about, _)| matches!(about, About::Resource(_)));
        let links: Vec<String> = things.filter_map(|(_, named)| named.link.clone()).collect();
        let limit = links.len() as u64;
        let of: fn(&mut Self) -> &mut Standings = |work| &mut work.standings;
        self.standings.show(&self.chain, links, limit, cx, of);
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

    fn more(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        let rows = self.rows(shelf);
        self.shown.insert(shelf, rows + MORE);
        self.is_stale = true;
        self.shows = self.shows_at(self.now);
        cx.notify();
    }

    fn told(&self, look: Look) -> Vec<&Seat> {
        if self.opened.ready().is_none() {
            return Vec::new();
        }
        let mut told: Vec<&Seat> = match (&self.page, look) {
            (Some(Page::Agents(agent)), Look::Activity) => {
                self.seats().filter(|seat| seat.agent == *agent).collect()
            }
            (Some(Page::Agents(agent)), Look::Work) => (self.seats())
                .filter(|seat| seat.agent == *agent && seat.place.is_none())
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

    /// The conversations whose asks and answers the page tells, the newest first.
    pub(crate) fn recorded(&self, look: Look) -> Vec<u64> {
        let told = self.told(look).into_iter();
        told.map(|seat| seat.conversation).collect()
    }

    /// Those of them that rest before they are over: what each waits for, or why it stopped.
    pub(crate) fn resting(&self, look: Look) -> BTreeMap<u64, Stands> {
        let Some(Basis {
            asking, failing, ..
        }) = &self.basis
        else {
            return BTreeMap::new();
        };
        let told = self.told(look).into_iter();
        let stand = told.map(|seat| {
            let (stands, _) = stood(&[seat], asking, failing, None, &self.chain);
            (seat.conversation, stands)
        });
        stand.filter(|(_, stands)| stands.is_resting()).collect()
    }

    /// How the piece of work that is open stands.
    pub(crate) fn opened_stands(&self) -> Option<&Stands> {
        let (_, work) = self.shelves.get(&self.at_hand()?)?;
        Some(&work.stands)
    }
}

impl Agents {
    pub(crate) fn work_page(&self) -> Option<Page> {
        match self.active_screen() {
            Screen::Work => Some(Page::Everyones),
            Screen::Subject => Some(Page::Subject(self.subject.clone())),
            Screen::Agent(agent) if self.look != Look::Log => Some(Page::Agents(agent)),
            _ => None,
        }
    }

    fn around_the_work<R>(&self, act: impl FnOnce(&Around<'_>) -> R) -> Option<R> {
        let roll = self.roll();
        let around = Around {
            roster: roll.roster.ready()?,
            names: self.accounts.names(),
            chain: &self.chain,
            look: self.look,
            tip: self.now,
        };
        Some(act(&around))
    }

    pub(crate) fn settle_work(&mut self, cx: &mut Context<Self>) {
        if matches!(self.screen, Screen::List | Screen::Work | Screen::Stats) {
            tell(&self.day, cx, |day, _| day.forget());
        }
        let Some(page) = self.work_page() else {
            return tell(&self.work, cx, State::rest);
        };
        if self.usage().tab != Tab::Record {
            tell(&self.day, cx, day::State::let_go);
        }
        self.around_the_work(|around| {
            tell(&self.work, cx, |work, cx| work.follow(page, around, cx));
        });
    }

    pub(crate) fn work_ticked(&mut self, cx: &mut Context<Self>) {
        self.around_the_work(|around| {
            tell(&self.work, cx, |work, cx| work.ticked(around, cx));
        });
    }

    pub(crate) fn work_shelf_more(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        tell(&self.work, cx, |work, cx| work.more(shelf, cx));
    }
}

#[cfg(test)]
mod tests;
