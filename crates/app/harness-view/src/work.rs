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

use crate::day::{Across, Hand, Past, Worked};
use crate::places::Opening;
use crate::read::{Card, Rooms, Roster, name_rooms, page, room_of, waited_at};
use crate::shelves::{Shelves, Top, Work, leave};
use crate::slot::Slot;
use crate::tokens::{HOUR, Range, window};
use crate::told::tell;
use crate::usage::DAY;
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
    pub hours: BTreeSet<u64>,
    pub open: Option<BoundConversation>,
}

impl Seat {
    pub(crate) fn is_asking(&self) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| open.asking != Asking::Idle)
    }

    pub(crate) fn last_moved(&self) -> u64 {
        let newest = || self.hours.last().copied().unwrap_or_default();
        self.open.as_ref().map_or_else(newest, |row| row.last_time)
    }

    pub(crate) fn moved_by(&self, by: u64) -> Option<u64> {
        let hour = *self.hours.range(..=by).next_back()?;
        let last = self.last_moved();
        Some(match (hour..=by).contains(&last) {
            true => last,
            false => hour,
        })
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
    /// The time the page was last drawn at, which its track ends at.
    pub now: u64,
    asked: Option<Day>,
    pub names: Reread<BTreeMap<About, Named>>,
    wanted: BTreeMap<About, ToName>,
    standings: Standings,
    shown: BTreeMap<Shelf, usize>,
    pub hand: Option<Hand>,
    pub track: Option<Bounds<Pixels>>,
    pub dragged: Option<Across>,
    pub panned: Option<Across>,
    pub came: design::Arrivals<String>,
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

/// The hours each conversation moved in.
type Moved = BTreeMap<u64, BTreeSet<u64>>;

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
    fn date(&mut self, conversation: u64, hours: BTreeSet<u64>) -> bool {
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

/// What a piece of work is called and what its lead says it is about.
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

impl Stands {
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
    pub worked: Option<Worked>,
    /// What had moved by the time the hand stands at, and whether there is more of it.
    pub past: Option<(Vec<Past>, bool)>,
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
        moved.entry(row.conversation).or_default().insert(row.hour);
    }
    Ok(moved)
}

async fn block(host: Host, rooms: Rooms, conversations: Vec<u64>) -> Result<Seats, Error> {
    let places = host.query_all(|after| harness_contract::ask::ThreadPlaces {
        conversations: conversations.clone(),
        page: page(after),
    });
    let open = host.query_all(|after| harness_contract::ask::StandingOf {
        conversations: conversations.clone(),
        page: page(after),
    });
    let (places, open) = futures::try_join!(places, open)?;
    let waited = open.iter().filter_map(|row| row.waiting.as_ref());
    name_rooms(&host, &rooms, waited.filter_map(waited_at)).await?;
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
            hours: BTreeSet::new(),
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
    let topic = host.query(harness_contract::ask::Topic { thread }).await?;
    let topic = topic.filter(|topic| !topic.trim().is_empty());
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
    let title = match about {
        About::Resource(_) => opening.and_then(|opening| opening.title),
        About::Conversation(_) => topic.clone(),
    };
    Ok(Named {
        title: title.filter(|title| !title.trim().is_empty()),
        link,
        topic,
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

pub(crate) fn waits_for_a_person(card: &Card, names: &Names, chain: &str) -> bool {
    let newest = card.waits.newest.as_ref();
    newest.is_some_and(|wait| holds_a_person(&Hold::of(&wait.event, chain), names))
}

/// How a conversation of the agent rests before it is over, by its card alone.
pub(crate) fn resting(card: &Card, conversation: u64, chain: &str) -> Option<Stands> {
    let mut failing = card.failing.iter().map(|failing| &failing.error);
    let failing = failing.find(|error| error.thread == conversation);
    let newest = card.waits.newest.as_ref();
    let held = newest.filter(|wait| wait.thread == conversation);
    let failing = failing.map(|error| Stands::Failing(error.text.clone()));
    failing.or_else(|| held.map(|wait| Stands::Held(Hold::of(&wait.event, chain))))
}

pub(crate) fn shelf(stands: &Stands, names: &Names) -> Shelf {
    match stands {
        Stands::Failing(_) => Shelf::Failing,
        Stands::Held(hold) if holds_a_person(hold, names) => Shelf::Held,
        Stands::Working => Shelf::Working,
        Stands::Held(_) | Stands::Stopped | Stands::Said(_, Tone::Quiet) => Shelf::Waiting,
        Stands::Said(..) | Stands::Answered => Shelf::Finished,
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
    pub(crate) fn of(rooms: Rooms) -> State {
        State {
            rooms,
            ..State::default()
        }
    }

    pub(crate) fn named(&self, about: &About) -> Option<&Named> {
        self.names.ready()?.get(about)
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

    fn is_in(&self) -> bool {
        self.asked.is_some() && self.hours.values().all(|part| part.read.is_some())
    }

    /// The hours the conversation moved in, by every part of the day.
    fn hours_of(&self, conversation: u64) -> BTreeSet<u64> {
        let parts = self.hours.values().filter_map(|part| part.read.as_ref());
        let moved = parts.filter_map(|moved| moved.get(&conversation)).flatten();
        let is_at_work = |day: &&Day| day.working.contains(&conversation);
        let now = self.asked.as_ref().filter(is_at_work);
        let now = now.map(|day| day.to - HOUR);
        moved.copied().chain(now).collect()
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
            failing: failing
                .map(|failing| (failing.error.thread, failing.error.text.clone()))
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
        let owner = basis.owners.get(about);
        let (stands, whose) = stood(&seats, &basis.asking, &basis.failing, owner, &self.chain);
        let lead = seats.get(whose.unwrap_or_default())?;
        let last = seats.iter().map(|seat| seat.last_moved()).max();
        let closed_at = basis.closed.get(about).copied();
        let all_closed = seats.iter().all(|seat| seat.open.is_none());
        let moved = closed_at.filter(|_| all_closed).or(last);
        Some(Work {
            lead: Lead::of(lead),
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
        let worked = self.worked();
        Shows {
            landed: self.opened.ready().is_some(),
            refused: self.opened.failed().cloned(),
            shelves: shelves.collect(),
            past: worked.as_ref().and_then(|_| self.past()),
            worked,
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

    /// The reader asked for more of it, or moved the hand: it is drawn again at the time it was, and
    /// what it draws now is named as `follow` hears of it.
    pub(crate) fn asked_otherwise(&mut self, cx: &mut Context<Self>) {
        self.is_stale = true;
        self.shows = self.shows_at(self.now);
        cx.notify();
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = &Hold> {
        let rows = self.shows.shelves.iter().flat_map(|shelved| &shelved.rows);
        rows.filter_map(|row| match &row.stands {
            Stands::Held(hold) => Some(hold),
            _ => None,
        })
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
        let past = self.shows.past.iter().flat_map(|(past, _)| past);
        wanted.extend(past.map(|past| (past.about.clone(), ToName::of(&past.lead))));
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

    fn rest(&mut self) {
        if self.page.take().is_none() {
            return;
        }
        if let Some(day) = self.asked.take() {
            self.restless.extend(day.working);
        }
        self.basis = None;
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
                move |work, read, cx| {
                    if work.hours_landed(hours, read) {
                        work.follow_blocks(cx);
                        cx.emit(Landed);
                    }
                },
            ));
        }
        self.follow_blocks(cx);
    }

    fn hours_landed(&mut self, hours: Hours, read: Result<Moved, Error>) -> bool {
        let Some(part) = self.hours.get_mut(&hours) else {
            return false;
        };
        if let Ok(after) = &read {
            let before = part.read.as_ref();
            let before = before.unwrap_or(const { &Moved::new() });
            self.restless.extend(differing(before, after));
        }
        let moved = part.land(read);
        self.is_stale |= moved;
        moved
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
                seat.hours = hours.clone();
                self.pieces.moved.insert(seat.about.clone());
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
                move |work: &mut Self, reading| {
                    self::block(reading.host(), work.rooms.clone(), conversations.clone())
                },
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
        self.asked_otherwise(cx);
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
        let Some(page) = self.work_page() else {
            return tell(&self.work, cx, |work, _| work.rest());
        };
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
