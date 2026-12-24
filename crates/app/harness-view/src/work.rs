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

/// All the shelves are laid from beside the day's answers: while it is the same, so are they.
#[derive(PartialEq)]
struct Basis {
    page: Page,
    laid: bool,
    /// The agents whose work is listed.
    listed: BTreeSet<u64>,
    asking: BTreeSet<u64>,
    failing: BTreeMap<u64, String>,
    /// Those a piece of work waits for who are persons.
    people: BTreeSet<u64>,
    /// What each piece of work's own program says of it.
    owners: Vec<Standing>,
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
    pub opened: Loadable<()>,
    shelves: BTreeMap<Shelf, Vec<Work>>,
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
    working: Vec<u64>,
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
        let working = asking_of(roster).into_iter().collect();
        Some(Day {
            agents,
            working,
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

#[derive(Default)]
struct Block {
    moved: Moved,
    seats: Slot<Vec<Seat>>,
}

impl Block {
    fn date(&mut self) {
        for seat in self.seats.read.iter_mut().flatten() {
            let hours = self.moved.get(&seat.conversation);
            seat.hours = hours.cloned().unwrap_or_default();
        }
    }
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

/// One piece of work: its conversations, the lead before the newest, and how it stands.
#[derive(Clone, Debug, PartialEq)]
struct Work {
    about: About,
    seats: Vec<Seat>,
    stands: Stands,
    moved: u64,
}

impl Work {
    fn lead(&self) -> &Seat {
        &self.seats[0]
    }

    fn row(&self, now: u64) -> Row {
        Row {
            about: self.about.clone(),
            lead: Lead::of(self.lead()),
            stands: self.stands.clone(),
            ago: self.ago(now),
        }
    }

    fn ago(&self, now: u64) -> Option<String> {
        let is_said = self.stands != Stands::Working;
        is_said.then(|| design::ago(now, self.moved))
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

async fn block(host: Host, rooms: Rooms, conversations: Vec<u64>) -> Result<Vec<Seat>, Error> {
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
        Seat {
            conversation: at.conversation,
            agent: at.agent,
            about: About::of(place.as_ref(), at.conversation),
            place,
            hours: BTreeSet::new(),
            open: open.remove(&at.conversation),
        }
    });
    let mut seats: Vec<Seat> = seats.collect();
    seats.sort_by_key(|seat| seat.conversation);
    Ok(seats)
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
    seats: &[Seat],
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

    fn owner(&self, about: &About) -> Option<&Standing> {
        let link = self.named(about)?.link.as_deref()?;
        self.standings.answer(link)
    }

    pub(crate) fn seats(&self) -> impl DoubleEndedIterator<Item = &Seat> {
        let read = self.blocks.values().flat_map(|block| &block.seats.read);
        read.flatten()
    }

    fn moved(&self) -> Option<Moved> {
        let day = self.asked.as_ref()?;
        let mut moved = Moved::new();
        for part in self.hours.values() {
            for (conversation, hours) in part.read.as_ref()? {
                moved.entry(*conversation).or_default().extend(hours);
            }
        }
        for conversation in &day.working {
            moved
                .entry(*conversation)
                .or_default()
                .insert(day.to - HOUR);
        }
        Some(moved)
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
        let all_read = self.moved().is_some() && blocks.all(|block| block.seats.read.is_some());
        self.opened = match (all_read, refused) {
            (true, _) => Loadable::Ready(()),
            (false, Some(refusal)) => Loadable::Failed(refusal.clone()),
            (false, None) => Loadable::Idle,
        };
    }

    fn basis(&self, page: &Page, around: &Around<'_>) -> Basis {
        let listed = |card: &&Card| card.setup.standing != identity_contract::Standing::Revoked;
        let failing = around.roster.cards().filter(listed);
        let failing = failing.flat_map(|card| &card.failing);
        let names = self.names.ready().into_iter().flat_map(BTreeMap::values);
        let links = names.filter_map(|named| named.link.as_deref());
        let owners = links.filter_map(|link| self.standings.answer(link).cloned());
        let works = self.shelves.values().flatten();
        let holds = works.filter_map(|work| match &work.stands {
            Stands::Held(hold) => Some(hold),
            _ => None,
        });
        let people = holds
            .flat_map(Hold::accounts)
            .filter(|account| is_a_person(*account, around.names));
        Basis {
            page: page.clone(),
            laid: around.look == Look::Work,
            listed: (around.roster.cards().filter(listed))
                .map(|card| card.setup.agent)
                .collect(),
            asking: asking_of(around.roster),
            failing: failing
                .map(|failing| (failing.error.thread, failing.error.text.clone()))
                .collect(),
            people: people.collect(),
            owners: owners.collect(),
        }
    }

    fn shelved(&self, basis: &Basis, around: &Around<'_>) -> BTreeMap<Shelf, Vec<Work>> {
        if !basis.laid || self.opened.ready().is_none() {
            return BTreeMap::new();
        }
        let Around {
            names,
            chain,
            tip: now,
            ..
        } = *around;
        let Basis {
            listed,
            asking,
            failing,
            ..
        } = basis;
        let agent = self.agent();
        let since = now.saturating_sub(DAY + HOUR);
        let mut by_subject: BTreeMap<&About, Vec<Seat>> = BTreeMap::new();
        for seat in self.seats() {
            let recent = seat.last_moved() >= since || asking.contains(&seat.conversation);
            let its = agent.is_none_or(|agent| agent == seat.agent);
            let on_the_page = recent && its && listed.contains(&seat.agent);
            if on_the_page {
                by_subject
                    .entry(&seat.about)
                    .or_default()
                    .push(seat.clone());
            }
        }
        let mut shelves: BTreeMap<Shelf, Vec<Work>> = BTreeMap::new();
        for (about, mut seats) in by_subject {
            seats.sort_by_key(|seat| u64::MAX - seat.conversation);
            let (stands, whose) = stood(&seats, asking, failing, self.owner(about), chain);
            if let Some(at) = whose {
                seats[..=at].rotate_right(1);
            }
            let last = seats.iter().map(Seat::last_moved).max().unwrap_or_default();
            let closed_at = self.named(about).and_then(|named| named.closed_at);
            let all_closed = seats.iter().all(|seat| seat.open.is_none());
            let moved = closed_at.filter(|_| all_closed).unwrap_or(last);
            let work = Work {
                about: about.clone(),
                seats,
                stands,
                moved,
            };
            shelves
                .entry(shelf(&work.stands, names))
                .or_default()
                .push(work);
        }
        for (shelf, works) in &mut shelves {
            match shelf {
                Shelf::Working => {
                    works.sort_by_key(|work| u64::MAX - work.lead().conversation);
                }
                Shelf::Failing | Shelf::Held | Shelf::Waiting => {
                    works.sort_by_key(|work| u64::MAX - work.moved);
                }
                Shelf::Finished => *works = in_turns(std::mem::take(works)),
            }
        }
        shelves
    }

    fn rows(&self, shelf: Shelf) -> usize {
        self.shown.get(&shelf).copied().unwrap_or(match shelf {
            Shelf::Waiting => 0,
            Shelf::Failing | Shelf::Held | Shelf::Working | Shelf::Finished => DRAWN,
        })
    }

    fn drawn(&self) -> impl Iterator<Item = (Shelf, &[Work], &[Work])> {
        let shelves = self.shelves.iter();
        shelves.map(move |(shelf, works)| {
            let (drawn, rest) = works.split_at(self.rows(*shelf).min(works.len()));
            (*shelf, drawn, rest)
        })
    }

    fn shows_at(&self, now: u64) -> Shows {
        let shelves = self.drawn().map(|(shelf, drawn, rest)| Shelved {
            shelf,
            rows: drawn.iter().map(|work| work.row(now)).collect(),
            more: !rest.is_empty(),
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

    fn to_name(&self) -> BTreeMap<About, ToName> {
        let opened = match &self.page {
            Some(Page::Subject(opened)) => opened.as_deref(),
            _ => None,
        };
        let of_the_day: BTreeSet<&About> = self.seats().map(|seat| &seat.about).collect();
        let mut wanted = self.wanted.clone();
        wanted.retain(|about, _| of_the_day.contains(about));
        let past = self.shows.past.iter().flat_map(|(past, _)| past);
        wanted.extend(past.map(|past| (past.about.clone(), ToName::of(&past.lead))));
        for (_, drawn, rest) in self.drawn() {
            for (at, work) in drawn.iter().chain(rest).enumerate() {
                let is_opened = Some(work.about.key().as_str()) == opened;
                let shown = at < drawn.len() || is_opened;
                if shown || wanted.contains_key(&work.about) {
                    let lead = Lead::of(work.lead());
                    wanted.insert(work.about.clone(), ToName::of(&lead));
                }
            }
        }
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
        self.asked = None;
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
        let basis = self.basis(&page, around);
        self.page = Some(page);
        let is_laid = !std::mem::take(&mut self.is_stale) && self.basis.as_ref() == Some(&basis);
        if is_laid {
            return;
        }
        self.open();
        self.shelves = self.shelved(&basis, around);
        self.basis = Some(basis);
        self.show(around.tip, cx);
        self.follow_names(cx);
    }

    fn read_the_day(&mut self, around: &Around<'_>, cx: &mut Context<Self>) {
        let day = Day::of(around);
        let due = day.is_some() && day != self.asked;
        if due {
            self.asked = day;
            self.read(cx);
        }
    }

    fn ticked(&mut self, around: &Around<'_>, cx: &mut Context<Self>) {
        if self.page.is_none() {
            return;
        }
        self.read_the_day(around, cx);
        let is_due = {
            let rows = self.shows.shelves.iter().flat_map(|shelved| &shelved.rows);
            let works = self.drawn().flat_map(|(_, drawn, _)| drawn);
            let mut drawn = rows.zip(works);
            drawn.any(|(row, work)| row.ago != work.ago(around.tip))
        };
        if is_due {
            self.show(around.tip, cx);
        }
    }

    /// Asks for each part of the day that nothing stands for.
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let Some(parts) = self.asked.as_ref().map(Day::parts) else {
            return;
        };
        self.hours.retain(|hours, _| parts.contains(hours));
        for hours in parts {
            let part = self.hours.entry(hours).or_default();
            if part.stands() {
                continue;
            }
            part.follows = Some(cx.keep(
                move |_: &mut Self, reading| moved_in(reading.host(), hours),
                move |work, read, cx| work.hours_landed(hours, read, cx),
            ));
        }
        self.follow_blocks(cx);
    }

    fn hours_landed(&mut self, hours: Hours, read: Result<Moved, Error>, cx: &mut Context<Self>) {
        if let Some(part) = self.hours.get_mut(&hours) {
            part.land(read);
            self.follow_blocks(cx);
        }
    }

    fn follow_blocks(&mut self, cx: &mut Context<Self>) {
        self.is_stale = true;
        cx.emit(Landed);
        let Some(moved) = self.moved() else {
            return;
        };
        let of_a_block = PageRequest::default().limit();
        let mut blocks: BTreeMap<u64, Moved> = BTreeMap::new();
        for (conversation, hours) in moved {
            let its = blocks.entry(conversation / of_a_block).or_default();
            its.insert(conversation, hours);
        }
        self.blocks.retain(|at, _| blocks.contains_key(at));
        for (at, moved) in blocks {
            let held = self.blocks.entry(at).or_default();
            let asks_the_same = held.seats.stands() && held.moved.keys().eq(moved.keys());
            let conversations: Vec<u64> = moved.keys().copied().collect();
            held.moved = moved;
            held.date();
            if asks_the_same {
                continue;
            }
            held.seats.follows = Some(cx.keep(
                move |work: &mut Self, reading| {
                    block(reading.host(), work.rooms.clone(), conversations.clone())
                },
                move |work, read, cx| work.block_landed(at, read, cx),
            ));
        }
    }

    fn block_landed(&mut self, at: u64, read: Result<Vec<Seat>, Error>, cx: &mut Context<Self>) {
        if let Some(block) = self.blocks.get_mut(&at) {
            block.seats.land(read);
            block.date();
            self.is_stale = true;
            cx.emit(Landed);
        }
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
            (Some(Page::Subject(subject)), _) => (self.seats())
                .filter(|seat| Some(seat.about.key()) == *subject)
                .collect(),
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
            let alone = std::slice::from_ref(seat);
            let (stands, _) = stood(alone, asking, failing, None, &self.chain);
            (seat.conversation, stands)
        });
        stand.filter(|(_, stands)| stands.is_resting()).collect()
    }

    /// How the piece of work that is open stands.
    pub(crate) fn opened_stands(&self) -> Option<&Stands> {
        let Some(Page::Subject(Some(opened))) = &self.page else {
            return None;
        };
        let mut works = self.shelves.values().flatten();
        let work = works.find(|work| work.about.key() == *opened)?;
        Some(&work.stands)
    }
}

fn in_turns(mut works: Vec<Work>) -> Vec<Work> {
    works.sort_by_key(|work| u64::MAX - work.moved);
    let mut turn: BTreeMap<(u64, Option<String>), usize> = BTreeMap::new();
    let mut placed: Vec<(usize, Work)> = works
        .into_iter()
        .map(|work| {
            let lead = work.lead();
            let room = match work.about {
                About::Conversation(_) => lead.place.as_ref().map(|place| place.room()),
                About::Resource(_) => None,
            };
            let of_its_place = turn.entry((lead.agent, room)).or_default();
            *of_its_place += 1;
            (*of_its_place, work)
        })
        .collect();
    placed.sort_by_key(|(turn, _)| *turn);
    placed.into_iter().map(|(_, work)| work).collect()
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
