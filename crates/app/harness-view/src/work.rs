//! What the agents worked on over the last day: each conversation that moved, by the resource it is
//! about, where harness and that resource's program say it stands, and the names it is shown by,
//! read for the ones about to be drawn. `shelved` says which part of the page each stands in.
use std::collections::{BTreeMap, BTreeSet, HashSet};

use harness_contract::{Asking, BoundConversation, PageRequest, Place};
use store::standings::{On, Stage, Standing, Tone};
use view::accounts::{Names, Principal};
use view::labels::Standings;
use view::prelude::*;
use working_view::{Hold, Turns};

use crate::day::Past;
use crate::places::Opening;
use crate::read::{Card, Rooms, Roster, name_rooms, page, room_of, waited_at};
use crate::record::Run;
use crate::tokens::{HOUR, Range, window};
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

/// The day's work. `asked` is what its read took from the roster and the clock, which no answer says.
#[derive(Default)]
pub(crate) struct State {
    hours: BTreeMap<Hours, Part<Moved>>,
    blocks: BTreeMap<u64, Block>,
    pub opened: Loadable<()>,
    pub shelves: BTreeMap<Shelf, Vec<Work>>,
    shelving: bool,
    drawn_as: Option<Shows>,
    asked: Option<Day>,
    pub names: Reread<BTreeMap<About, Named>>,
    wanted: BTreeMap<About, ToName>,
    standings: Standings,
    pub turns: Turns,
    shown: BTreeMap<Shelf, usize>,
    pub leads_of_finished_rows: Vec<u64>,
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

#[derive(Default)]
struct Part<T> {
    read: Option<T>,
    refused: Option<Error>,
    follows: Option<view::Task<()>>,
}

impl<T> Part<T> {
    fn land(&mut self, read: Result<T, Error>) {
        match read {
            Ok(read) => {
                self.read = Some(read);
                self.refused = None;
            }
            Err(refusal) => self.refused = Some(refusal),
        }
    }

    fn stands(&self) -> bool {
        self.follows.is_some() && self.refused.is_none()
    }
}

/// The hours each conversation moved in.
type Moved = BTreeMap<u64, BTreeSet<u64>>;

#[derive(Default)]
struct Block {
    moved: Moved,
    seats: Part<Vec<Seat>>,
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

/// What is drawn of the day: whose asks, and each shelf's rows with how many it holds.
#[derive(PartialEq)]
struct Shows {
    landed: bool,
    refused: Option<Error>,
    recorded: Vec<u64>,
    day: Option<crate::day::Worked>,
    past: Option<(Vec<Past>, bool)>,
    shelves: Vec<(Shelf, Vec<Row>, usize)>,
}

/// A row: its work, each conversation of it and whether that is over, how it stands, how long ago.
type Row = (About, Vec<(u64, bool)>, Stands, String);

/// One piece of work: its conversations, the lead before the newest, and how it stands.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Work {
    pub about: About,
    pub seats: Vec<Seat>,
    pub stands: Stands,
    pub moved: u64,
}

impl Work {
    pub(crate) fn lead(&self) -> &Seat {
        &self.seats[0]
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
    fn of(seat: &Seat) -> ToName {
        ToName {
            conversation: seat.conversation,
            closed: seat.open.is_none(),
            place: seat.place.clone(),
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
        _ => None,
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

fn holds_a_person(hold: &Hold, names: &Names) -> bool {
    let person = |account: u64| {
        let kind = names.kind(&Principal::Account(account));
        matches!(kind, Some(identity_contract::Kind::User))
    };
    hold.accounts().into_iter().any(person)
}

pub(crate) fn waits_for_a_person(card: &Card, names: &Names, chain: &str) -> bool {
    let newest = card.waits.newest.as_ref();
    newest.is_some_and(|wait| holds_a_person(&Hold::of(&wait.event, chain), names))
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
    asking: &HashSet<u64>,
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

fn asking_of(cards: &[&Card]) -> HashSet<u64> {
    cards
        .iter()
        .flat_map(|card| &card.asking)
        .filter(|said| said.thread.asking != Asking::Idle && !said.thread.closed)
        .map(|said| said.thread.id)
        .collect()
}

impl State {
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

    fn shelved(
        &self,
        (roster, names): (&Roster, &Names),
        agent: Option<u64>,
        chain: &str,
        now: u64,
    ) -> BTreeMap<Shelf, Vec<Work>> {
        if self.opened.ready().is_none() {
            return BTreeMap::new();
        }
        let cards: Vec<&Card> = roster
            .agents
            .iter()
            .filter(|card| card.setup.standing != identity_contract::Standing::Revoked)
            .collect();
        let asking = asking_of(&cards);
        let failing: BTreeMap<u64, String> = cards
            .iter()
            .flat_map(|card| &card.failing)
            .map(|failing| (failing.error.thread, failing.error.text.clone()))
            .collect();
        let since = now.saturating_sub(DAY + HOUR);
        let mut by_subject: BTreeMap<&About, Vec<Seat>> = BTreeMap::new();
        for seat in self.seats() {
            let recent = seat.last_moved() >= since || asking.contains(&seat.conversation);
            let its = agent.is_none_or(|agent| agent == seat.agent);
            let listed = cards.iter().any(|card| card.setup.agent == seat.agent);
            let on_the_page = recent && its && listed;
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
            let (stands, whose) = stood(&seats, &asking, &failing, self.owner(about), chain);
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

    pub(crate) fn drawn<'a>(&self, shelf: Shelf, works: &'a [Work]) -> (&'a [Work], bool) {
        let rows = self.rows(shelf).min(works.len());
        (&works[..rows], works.len() > rows)
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = &Hold> {
        let drawn =
            (self.shelves.iter()).flat_map(move |(shelf, works)| self.drawn(*shelf, works).0);
        drawn.filter_map(|work| match &work.stands {
            Stands::Held(hold) => Some(hold),
            _ => None,
        })
    }

    fn to_name(&self, opened: Option<&str>, past: &[Past]) -> BTreeMap<About, ToName> {
        let of_the_day: BTreeSet<&About> = self.seats().map(|seat| &seat.about).collect();
        let mut wanted = self.wanted.clone();
        wanted.retain(|about, _| of_the_day.contains(about));
        let past = past.iter();
        wanted.extend(past.map(|past| (past.about.clone(), ToName::of(&past.seat))));
        for (shelf, works) in &self.shelves {
            let (drawn, _) = self.drawn(*shelf, works);
            for (at, work) in works.iter().enumerate() {
                let is_opened = Some(work.about.key().as_str()) == opened;
                let shown = at < drawn.len() || is_opened;
                if shown || wanted.contains_key(&work.about) {
                    wanted.insert(work.about.clone(), ToName::of(work.lead()));
                }
            }
        }
        wanted
    }

    pub(crate) fn span(&self) -> Option<(u64, u64)> {
        let asked = self.asked.as_ref()?;
        Some((asked.from, asked.to))
    }

    pub(crate) fn rest(&mut self) {
        self.asked = None;
        for part in self.hours.values_mut() {
            part.follows = None;
        }
        for block in self.blocks.values_mut() {
            block.seats.follows = None;
        }
        self.wanted.clear();
        self.names.rest();
        self.turns = Turns::default();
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
    pub(crate) fn work_of(&self) -> Option<Option<u64>> {
        match self.active_screen() {
            Screen::Work | Screen::Subject => Some(None),
            Screen::Agent(agent) if self.look != Look::Log => Some(Some(agent)),
            _ => None,
        }
    }

    fn work_day(&self) -> Option<Day> {
        let roster = self.roster.ready()?;
        let nothing_to_draw_it_on = self.now == 0 || self.work_of().is_none();
        if nothing_to_draw_it_on {
            return None;
        }
        let (from, to) = window(self.now, Range::Day);
        let mut agents: Vec<u64> = roster
            .agents
            .iter()
            .filter(|card| card.last_time.is_some_and(|last| last >= from))
            .map(|card| card.setup.agent)
            .collect();
        agents.sort_unstable();
        let cards: Vec<&Card> = roster.agents.iter().collect();
        let mut working: Vec<u64> = asking_of(&cards).into_iter().collect();
        working.sort_unstable();
        Some(Day {
            agents,
            working,
            from,
            to,
        })
    }

    pub(crate) fn read_work(&mut self, cx: &mut Context<Self>) {
        let Some(day) = self.work_day() else {
            return;
        };
        let parts = day.parts();
        self.work.asked = Some(day);
        self.work.hours.retain(|hours, _| parts.contains(hours));
        for hours in parts {
            let part = self.work.hours.entry(hours).or_default();
            if part.stands() {
                continue;
            }
            part.follows = Some(cx.keep(
                move |_: &mut Self, reading| moved_in(reading.host(), hours),
                move |view, read, cx| view.hours_landed(hours, read, cx),
            ));
        }
        self.follow_blocks(cx);
    }

    fn hours_landed(&mut self, hours: Hours, read: Result<Moved, Error>, cx: &mut Context<Self>) {
        if let Some(part) = self.work.hours.get_mut(&hours) {
            part.land(read);
            self.follow_blocks(cx);
        }
    }

    fn follow_blocks(&mut self, cx: &mut Context<Self>) {
        let Some(moved) = self.work.moved() else {
            return self.shelve_once_all_that_moved_has_landed(cx);
        };
        let of_a_block = PageRequest::default().limit();
        let mut blocks: BTreeMap<u64, Moved> = BTreeMap::new();
        for (conversation, hours) in moved {
            let its = blocks.entry(conversation / of_a_block).or_default();
            its.insert(conversation, hours);
        }
        self.work.blocks.retain(|at, _| blocks.contains_key(at));
        for (at, moved) in blocks {
            let held = self.work.blocks.entry(at).or_default();
            let asks_the_same = held.seats.stands() && held.moved.keys().eq(moved.keys());
            let conversations: Vec<u64> = moved.keys().copied().collect();
            held.moved = moved;
            held.date();
            if asks_the_same {
                continue;
            }
            held.seats.follows = Some(cx.keep(
                move |view: &mut Self, reading| {
                    block(reading.host(), view.rooms.clone(), conversations.clone())
                },
                move |view, read, cx| view.block_landed(at, read, cx),
            ));
        }
        self.shelve_once_all_that_moved_has_landed(cx);
    }

    fn block_landed(&mut self, at: u64, read: Result<Vec<Seat>, Error>, cx: &mut Context<Self>) {
        if let Some(block) = self.work.blocks.get_mut(&at) {
            block.seats.land(read);
            block.date();
            self.shelve_once_all_that_moved_has_landed(cx);
        }
    }

    fn shelve_once_all_that_moved_has_landed(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.work.shelving, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |view, cx| {
                view.work.shelving = false;
                view.work.open();
                view.work.shelves = view.shelved();
                if view.work.drawn_as.as_ref() != Some(&view.work_shows()) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn shelved(&self) -> BTreeMap<Shelf, Vec<Work>> {
        match (self.work_of(), self.look, self.roster.ready()) {
            (Some(agent), Look::Work, Some(roster)) => {
                let who = (roster, self.accounts.names());
                self.work.shelved(who, agent, &self.chain, self.now)
            }
            _ => BTreeMap::new(),
        }
    }

    pub(crate) fn work_due(&mut self, cx: &mut Context<Self>) {
        let day = self.work_day();
        let due = day.is_some() && day != self.work.asked;
        if due {
            self.read_work(cx);
        }
    }

    fn work_shows(&self) -> Shows {
        let opened = &self.work.opened;
        let shelves = self.work.shelves.iter().map(|(shelf, works)| {
            let (drawn, _) = self.work.drawn(*shelf, works);
            let rows = drawn.iter().map(|work| {
                let ago = design::ago(self.now, work.moved);
                let its = work.seats.iter();
                let its = its.map(|seat| (seat.conversation, seat.open.is_none()));
                (work.about.clone(), its.collect(), work.stands.clone(), ago)
            });
            (*shelf, rows.collect(), works.len())
        });
        Shows {
            landed: opened.ready().is_some(),
            refused: opened.failed().cloned(),
            recorded: self.recorded(),
            day: self.worked(),
            past: self.past(),
            shelves: shelves.collect(),
        }
    }

    fn read_names(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.work.names,
            |view, reading| {
                let held = view.work.names.ready().cloned().unwrap_or_default();
                let works = view.work.wanted.clone();
                names(
                    reading.host(),
                    view.chain.clone(),
                    view.rooms.clone(),
                    works,
                    held,
                )
            },
            Self::read_names,
        );
    }

    pub(crate) fn settle_work(&mut self, cx: &mut Context<Self>) {
        let draws_none = self.work_of().is_none() || self.roster.ready().is_none();
        if draws_none {
            return;
        }
        self.work.shelves = self.shelved();
        let shelves = &self.work.shelves;
        let finished = shelves
            .get(&Shelf::Finished)
            .map(|works| self.work.drawn(Shelf::Finished, works).0)
            .unwrap_or_default();
        let finished = finished
            .iter()
            .map(|work| work.lead().conversation)
            .collect();
        let working = self.working();
        self.work.leads_of_finished_rows = finished;
        working_view::follow(
            self,
            |view| &mut view.work.turns,
            Self::work_doings,
            working,
            cx,
        );
        let names = self.work.names.ready().into_iter();
        let links: Vec<String> = names
            .flat_map(BTreeMap::values)
            .filter_map(|named| named.link.clone())
            .collect();
        let (chain, limit) = (self.chain.clone(), links.len() as u64);
        self.work
            .standings
            .show(&chain, links, limit, cx, |view| &mut view.work.standings);
        let (past, _) = self.past().unwrap_or_default();
        let wanted = self.work.to_name(self.subject.as_deref(), &past);
        if wanted != self.work.wanted {
            self.work.wanted = wanted;
            self.read_names(cx);
        }
        self.work.drawn_as = Some(self.work_shows());
    }

    pub(crate) fn work_shelf_more(&mut self, shelf: Shelf, cx: &mut Context<Self>) {
        let rows = self.work.rows(shelf);
        self.work.shown.insert(shelf, rows + MORE);
        cx.notify();
    }

    fn working(&self) -> Vec<u64> {
        let recorded = self.recorded().into_iter();
        recorded
            .filter(|conversation| {
                let run = self.record.run(*conversation);
                run.is_some_and(Run::asking)
            })
            .collect()
    }

    pub(crate) fn work_doings(&self) -> Vec<String> {
        let working = self.working().into_iter();
        working.map(|asked| self.work_doing(asked)).collect()
    }

    pub(crate) fn work_doing(&self, conversation: u64) -> String {
        let turn = self.work.turns.of(conversation);
        let state = match turn {
            Some(_) => harness_contract::ActivityState::Tools,
            None => harness_contract::ActivityState::Preparing,
        };
        match working_view::Doing::of(&state, turn) {
            working_view::Doing::Tool { words, .. } => words,
            other => other.words(),
        }
    }
}
