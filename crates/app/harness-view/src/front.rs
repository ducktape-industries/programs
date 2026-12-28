//! Everyone's work as its page tells it: what stopped until someone moves it, what waits on the
//! reader, who is at what now, what waits on others by the person, and what finished, an hour a
//! column. The view says what is read (`Read`); who is at work it follows itself, and a piece asks for
//! what it does now by itself.
use std::collections::{BTreeMap, BTreeSet};
use std::iter;

use harness_contract::{Op, Place};
use view::design::{Hand, HandOver, Moves, Stand};
use view::faces::Wearer;
use view::prelude::*;
use working_view::asks::{self, Ask, Asked, AskedHand, Pressed, icon_of};
use working_view::{AtWork, Busy, Hold, On, work_link};

use crate::Agents;
use crate::places::Opening;
use crate::told::tell;
use crate::ui::work::{called, says};
use crate::waits::held_by;
use crate::walked::List;
use crate::words::{place_label, serving_of};
use crate::work::{Page, Row, Shelf, Shelved, Stands};

const FIRST: usize = 5;

/// The ids that name a press of the page, the innermost last, for the keys to come back to it.
pub(crate) type Way = Vec<String>;

pub(crate) const LISTED: &str = "work";
pub(crate) const OPENS: &str = "opens";
pub(crate) const WAITING: &str = "work-waiting";

/// One piece of work as a line says it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub key: String,
    pub conversation: u64,
    pub agent: u64,
    pub wearer: Wearer,
    pub title: String,
    pub since: Option<u64>,
    pub words: String,
    pub link: Option<String>,
}

impl Line {
    pub(crate) fn id(&self, each: &str) -> String {
        format!("{each}-{}", self.key)
    }

    pub(crate) fn heard(&self, app: &App) -> String {
        let since = self.since;
        let ago = since.and_then(|since| app.timed(move |now| design::ago_in_words(now, since)));
        match ago {
            None => self.words.clone(),
            Some(ago) => format!("{ago}. {}", self.words),
        }
    }
}

/// One that stopped until someone moves it: why in its first words, and the whole where more follows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stop {
    pub line: Line,
    pub why: String,
    pub whole: Option<String>,
    /// No account of its agent's provider is ready, so asking again would stop it the same way.
    pub is_unserved: bool,
}

impl Stop {
    pub(crate) fn way(&self) -> Way {
        vec![self.line.id(LISTED), OPENS.to_owned()]
    }
}

/// Someone other than the reader, and what waits on them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Person {
    pub account: u64,
    pub name: String,
    pub wearer: Wearer,
    pub count: usize,
    /// Since when the first of them waits.
    pub oldest: Option<u64>,
    pub lines: Option<Vec<Line>>,
}

impl Person {
    pub(crate) fn said(&self, app: &App) -> String {
        let oldest = self.oldest;
        let oldest = oldest.and_then(|since| app.timed(move |now| design::ago(now, since)));
        let oldest = oldest.unwrap_or_default();
        match self.count {
            1 => say!(n1_thing_for_oldest, oldest),
            many => say!(many_things_oldest_for_oldest, many, oldest),
        }
    }

    pub(crate) fn id(&self) -> String {
        format!("work-on-{}", self.account)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Listed {
    pub count: usize,
    pub lines: Vec<Line>,
    pub more: bool,
}

/// All the page is told of what the view read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Read {
    pub chain: String,
    pub agents: BTreeMap<u64, (String, Wearer)>,
    pub stopped: Vec<Stop>,
    pub asks: Vec<Ask>,
    /// Since when each of them waits.
    pub asked_since: Vec<Option<u64>>,
    pub again: Vec<Line>,
    pub others: Vec<Person>,
    pub waits_on_others: usize,
    pub hours: Vec<(u64, usize)>,
    pub hour: Option<u64>,
    pub finished: Listed,
    pub waiting: Listed,
    pub refused: Option<String>,
    /// Whether an act is under way, and the conversation it asks again if it is that.
    pub sending: bool,
    pub asks_again: Option<u64>,
}

/// What an agent has at work now, one a piece however many conversations are at it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub agent: u64,
    pub count: usize,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub conversation: u64,
    pub title: String,
    /// How many conversations are at it.
    pub at_once: usize,
    /// Harness asks again for it by itself.
    pub again: bool,
    pub link: Option<String>,
}

/// What is done at a piece now: its mark and its words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Does {
    pub icon: String,
    pub words: String,
}

impl Piece {
    pub(crate) fn id(&self) -> String {
        format!("work-now-{}", self.conversation)
    }
}

/// What a press on the page asks of the view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Wants {
    Open(String),
    /// Open the piece of work this conversation is at.
    At(u64),
    Retry(u64),
    More(Shelf),
    Unfold(Shelf),
    Person(u64),
    Hour(Option<u64>),
    /// Read what came of the finished ones again.
    Answers,
}

pub(crate) struct Front {
    pub read: Read,
    at_work: Entity<AtWork>,
    pub said: Moves<u64, String>,
    pub hand: AskedHand,
    pub laid: bool,
    pub hours: HandOver,
    over: Option<usize>,
    every: BTreeSet<u64>,
    whole: BTreeSet<u64>,
    pub answers: design::Answers,
    left: Option<Way>,
}

impl EventEmitter<Wants> for Front {}

pub(crate) const ASKED: Asked<Front> = Asked {
    hand: |front| &mut front.hand,
    pressed: Front::pressed,
};

fn first_words(reason: &str) -> (String, Option<String>) {
    let reason = reason.trim();
    let line = reason.lines().next().unwrap_or_default();
    let said = line.split(['{', '<']).next().unwrap_or_default();
    let said = said.trim_end_matches([' ', ':', ',', '(']);
    let said = match said.is_empty() {
        true => line,
        false => said,
    };
    let goes_on = said.len() < reason.len();
    (design::capital(said), goes_on.then(|| reason.to_owned()))
}

impl Front {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            read: Read::default(),
            at_work: cx.new(|_| AtWork::default()),
            said: Moves::default(),
            hand: AskedHand::default(),
            laid: false,
            hours: HandOver::default(),
            over: None,
            every: BTreeSet::new(),
            whole: BTreeSet::new(),
            answers: design::Answers::default(),
            left: None,
        }
    }

    /// Who works now, which moves by itself: whoever waits for it to be read observes it too.
    pub(crate) fn at_work(&self) -> &Entity<AtWork> {
        &self.at_work
    }

    pub(crate) fn told(&mut self, read: Read, cx: &mut Context<Self>) {
        if self.read == read {
            return;
        }
        self.read = read;
        let chain = self.read.chain.clone();
        self.at_work.update(cx, |work, cx| work.follow(&chain, cx));
        cx.notify();
    }

    pub(crate) fn rest(&mut self, cx: &mut Context<Self>) {
        self.at_work.update(cx, AtWork::rest);
        self.read = Read::default();
        self.over = None;
    }

    pub(crate) fn left_by(&mut self, way: Way) {
        self.left = Some(way);
    }

    /// The press the person left the page by, or the page's first once it is read and that one is gone.
    pub(crate) fn way_back(&self) -> Option<Way> {
        let left = self.left.as_ref()?;
        let ways = self.ways();
        match ways.contains(left) {
            true => Some(left.clone()),
            false if self.at_work.get().is_read() => ways.into_iter().next(),
            false => None,
        }
    }

    /// The presses of the page that open or unfold, in the order it draws them.
    fn ways(&self) -> Vec<Way> {
        let read = &self.read;
        let asked: Vec<String> = match (self.laid, read.asks.is_empty()) {
            (true, _) => read.asks.iter().map(|ask| asks::line_id(&ask.id)).collect(),
            (false, true) => Vec::new(),
            (false, false) => vec![asks::TOLD.to_owned()],
        };
        let at_work = self.at_work.get();
        let groups = self.groups(at_work.busy().unwrap_or_default());
        let pieces = groups.iter();
        let pieces = pieces.flat_map(|group| &group.pieces[..self.first(group)]);
        let others = read.others.iter().flat_map(|person| {
            let id = person.id();
            let lines = person.lines.iter().flatten();
            let lines: Vec<String> = lines.map(|line| line.id(&id)).collect();
            iter::once(id).chain(lines)
        });
        let listed = |listed: &Listed| -> Vec<String> {
            listed.lines.iter().map(|line| line.id(LISTED)).collect()
        };
        let waiting = (read.waiting.count > 0).then(|| WAITING.to_owned());
        let alone = asked.into_iter().chain(pieces.map(Piece::id)).chain(others);
        let alone = alone.chain(listed(&read.finished));
        let alone = alone.chain(waiting).chain(listed(&read.waiting));
        let alone = alone.map(|id| vec![id]);
        read.stopped.iter().map(Stop::way).chain(alone).collect()
    }

    fn asks_again(&self, conversation: u64) -> bool {
        let mut again = self.read.again.iter();
        again.any(|line| line.conversation == conversation)
    }

    /// What is done at the piece now, asked by what draws it.
    pub(crate) fn does(&self, piece: &Piece) -> Does {
        let conversation = piece.conversation;
        let (icon, words) = match piece.again {
            true => (
                "refresh-cw".to_owned(),
                say!(asking_again_by_itself_in_text).to_owned(),
            ),
            false => self.at_work.tells(move |work| {
                let doing = work.doing(conversation);
                (doing.drawn_as().to_owned(), doing.act())
            }),
        };
        let words = match piece.at_once {
            1 => words,
            many => say!(words_many_at_once, words, many),
        };
        Does { icon, words }
    }

    fn pieces(&self, busy: &Busy) -> Vec<Piece> {
        let mut pieces: Vec<(Option<&str>, Piece)> = Vec::new();
        for work in &busy.works {
            let link = work.link.as_deref();
            let mut before = pieces.iter_mut();
            let same = before.find(|(at, _)| link.is_some() && *at == link);
            if let Some((_, piece)) = same {
                piece.at_once += 1;
                continue;
            }
            let title = work.on.as_ref().map(|on| on.words().to_owned());
            let title = title.unwrap_or_else(|| {
                say!(conversation_conversation, conversation = work.conversation)
            });
            let piece = Piece {
                conversation: work.conversation,
                title,
                at_once: 1,
                again: self.asks_again(work.conversation),
                link: work_link(&self.read.chain, busy.agent, work.conversation),
            };
            pieces.push((link, piece));
        }
        pieces.into_iter().map(|(_, piece)| piece).collect()
    }

    fn thing(&self, conversation: u64) -> Option<String> {
        let at_work = self.at_work.get();
        let busy = at_work.busy().unwrap_or_default();
        let mut works = busy.iter().flat_map(|busy| &busy.works);
        let work = works.find(|work| work.conversation == conversation)?;
        match work.on.as_ref()? {
            On::Thing(title) => Some(title.clone()),
            On::Words { .. } | On::Topic(_) => None,
        }
    }

    /// Who works on what, asked by what draws it.
    pub(crate) fn busy(&self) -> Vec<Busy> {
        (self.at_work).tells(|work| work.busy().unwrap_or_default().to_vec())
    }

    pub(crate) fn groups(&self, busy: &[Busy]) -> Vec<Group> {
        let mut groups: Vec<Group> = (busy.iter())
            .map(|busy| {
                let pieces = self.pieces(busy);
                Group {
                    agent: busy.agent,
                    count: pieces.len(),
                    pieces,
                }
            })
            .collect();
        let is_busy = |line: &&Line| {
            let mut works = busy.iter().flat_map(|busy| &busy.works);
            works.any(|work| work.conversation == line.conversation)
        };
        for line in self.read.again.iter().filter(|line| !is_busy(line)) {
            let piece = Piece {
                conversation: line.conversation,
                title: line.title.clone(),
                at_once: 1,
                again: true,
                link: work_link(&self.read.chain, line.agent, line.conversation),
            };
            match groups.iter_mut().find(|group| group.agent == line.agent) {
                Some(group) => {
                    group.count += 1;
                    group.pieces.push(piece);
                }
                None => groups.push(Group {
                    agent: line.agent,
                    count: 1,
                    pieces: vec![piece],
                }),
            }
        }
        groups
    }

    pub(crate) fn first(&self, group: &Group) -> usize {
        match self.every.contains(&group.agent) {
            true => group.pieces.len(),
            false => group.pieces.len().min(FIRST),
        }
    }

    pub(crate) fn left(&self, group: &Group) -> Option<usize> {
        let left = group.pieces.len().saturating_sub(FIRST);
        (left > 0).then_some(left)
    }

    pub(crate) fn shows_every(&mut self, agent: u64, cx: &mut Context<Self>) {
        if !self.every.remove(&agent) {
            self.every.insert(agent);
        }
        cx.notify();
    }

    pub(crate) fn is_whole(&self, conversation: u64) -> bool {
        self.whole.contains(&conversation)
    }

    pub(crate) fn shows_whole(&mut self, conversation: u64, cx: &mut Context<Self>) {
        if !self.whole.remove(&conversation) {
            self.whole.insert(conversation);
        }
        cx.notify();
    }

    fn began(&self, hour: usize) -> Option<u64> {
        self.read.hours.get(hour).map(|(began, _)| *began)
    }

    pub(crate) fn hour(&self) -> Option<usize> {
        let kept = self.read.hour;
        let kept = kept.and_then(|kept| {
            let mut hours = self.read.hours.iter();
            hours.position(|(began, _)| *began == kept)
        });
        self.over.or(kept)
    }

    pub(crate) fn hand_on_the_day(&mut self, hand: Hand, cx: &mut Context<Self>) {
        match hand {
            Hand::Over(at) => self.over = at,
            Hand::Settled(at) => {
                self.over = None;
                cx.emit(Wants::Hour(self.began(at)));
            }
            Hand::Pressed(at) => {
                let began = self
                    .began(at)
                    .filter(|began| self.read.hour != Some(*began));
                cx.emit(Wants::Hour(began));
            }
        }
        cx.notify();
    }

    fn leaves_by_the_ask(&mut self, ask: &str) {
        self.left_by(vec![match self.laid {
            true => asks::line_id(ask),
            false => asks::TOLD.to_owned(),
        }]);
    }

    fn pressed(&mut self, pressed: Pressed, cx: &mut Context<Self>) {
        let key = |at: usize| self.read.asks.get(at).map(|ask| ask.id.clone());
        match pressed {
            Pressed::Lay => {
                self.laid = !self.laid;
                cx.notify();
            }
            Pressed::Told => cx.notify(),
            Pressed::Open(at, _) => {
                if let Some(key) = key(at) {
                    self.leaves_by_the_ask(&key);
                    cx.emit(Wants::Open(key));
                }
            }
            Pressed::Answer(at) => {
                let ask = self.read.asks.get(at);
                match (ask.and_then(|ask| ask.answers.clone()), key(at)) {
                    (Some(link), _) => cx.host().open_link_beside(&link),
                    (None, Some(key)) => {
                        self.leaves_by_the_ask(&key);
                        cx.emit(Wants::Open(key));
                    }
                    (None, None) => {}
                }
            }
        }
    }
}

impl Agents {
    fn front_line(&self, shelf: Shelf, row: &Row) -> Line {
        let lead = &row.lead;
        let (title, _) = called(self, &row.about, lead);
        Line {
            key: row.about.key(),
            conversation: lead.conversation,
            agent: lead.agent,
            wearer: self.faces().of(lead.agent),
            title,
            since: row.since,
            words: says(self, shelf, row),
            link: self.link_to_work(&row.about),
        }
    }

    fn front_stop(&self, row: &Row) -> Option<Stop> {
        let Stands::Failing(reason) = &row.stands else {
            return None;
        };
        let (why, whole) = first_words(reason);
        let agent = self.called().name(row.lead.agent);
        let line = Line {
            words: format!("{agent}: {why}"),
            ..self.front_line(Shelf::Failing, row)
        };
        Some(Stop {
            line,
            why,
            whole,
            is_unserved: serving_of(self, row.lead.agent) == Some(0),
        })
    }

    fn front_ask(&self, row: &Row) -> (Ask, Option<u64>) {
        let lead = &row.lead;
        let names = self.called();
        let (title, topic) = called(self, &row.about, lead);
        let hold = row.stands.hold();
        let listens_at = match hold {
            Some(Hold::Message { channel, .. }) => Place::at(channel, None).ok(),
            _ => None,
        };
        let is_a_room =
            |place: &&Place| matches!(place, Place::Channel { .. } | Place::Thread { .. });
        let room = listens_at.as_ref().filter(is_a_room);
        let is_elsewhere = |room: &&Place| {
            let here = lead.place.as_ref().map(Place::room);
            here != Some(room.room())
        };
        let link = match room.filter(is_elsewhere) {
            Some(Place::Channel { channel } | Place::Thread { channel, .. }) => {
                Opening::room(channel, None).link(&self.chain)
            }
            _ => (self.work().named(&row.about)).and_then(|named| named.link.clone()),
        };
        let at = room.or(lead.place.as_ref());
        let place = match at {
            Some(place) => {
                let label = place_label(lead.agent, place, names);
                match is_a_room(&place) {
                    true => say!(in_label, label),
                    false => say!(on_label, label),
                }
            }
            None => say!(
                in_conversation_conversation,
                conversation = lead.conversation
            ),
        };
        let icon = match at {
            Some(place) => icon_of(&place.address().resource.program),
            None => "message-square",
        };
        let waits = hold.map(|hold| match hold {
            Hold::Account(_) | Hold::Accounts(_) => {
                say!(agent_waits_on_you, agent = names.name(lead.agent))
            }
            hold => say!(
                waiting_names,
                names = held_by(hold, lead.agent, names, &self.waits())
            ),
        });
        let said = topic.or(waits);
        let ask = Ask {
            id: row.about.key(),
            title,
            said: said.unwrap_or_default(),
            icon,
            place,
            opens: self.link_to_work(&row.about),
            answers: link,
        };
        (ask, row.since)
    }

    fn front_read(&self) -> Read {
        let work = self.work();
        let shows = &work.shows;
        let on = |shelf: Shelf| shows.shelves.iter().find(move |on| on.shelf == shelf);
        let rows = |shelf| on(shelf).into_iter().flat_map(|on| &on.rows);
        let listed = |shelf| match on(shelf) {
            Some(Shelved {
                rows, count, more, ..
            }) => Listed {
                count: *count,
                lines: rows.iter().map(|row| self.front_line(shelf, row)).collect(),
                more: *more && !rows.is_empty(),
            },
            None => Listed::default(),
        };
        let asks = rows(Shelf::Yours).map(|row| self.front_ask(row));
        let (asks, asked_since) = asks.unzip();
        let others = shows.others.iter().map(|waited| Person {
            account: waited.account,
            name: self.called().name(waited.account),
            wearer: self.faces().of(waited.account),
            count: waited.count,
            oldest: waited.oldest,
            lines: waited.rows.as_ref().map(|rows| {
                let rows = rows.iter();
                rows.map(|row| self.front_line(Shelf::Held, row)).collect()
            }),
        });
        let asks_again = match self.acting.as_ref().and_then(|act| act.sent.asks.as_ref()) {
            Some(Op::Retry { thread }) => Some(*thread),
            _ => None,
        };
        let roll = self.roll();
        let cards = roll.roster.ready().into_iter().flat_map(|all| all.cards());
        let agents = cards.map(|card| {
            let agent = card.setup.agent;
            (agent, (self.called().name(agent), self.faces().of(agent)))
        });
        Read {
            chain: self.chain.clone(),
            agents: agents.collect(),
            stopped: (rows(Shelf::Failing))
                .filter_map(|row| self.front_stop(row))
                .collect(),
            asks,
            asked_since,
            again: (rows(Shelf::Again))
                .map(|row| self.front_line(Shelf::Again, row))
                .collect(),
            others: others.collect(),
            waits_on_others: on(Shelf::Held).map_or(0, |held| held.count),
            hours: shows.hours.clone(),
            hour: shows.hour,
            finished: listed(Shelf::Finished),
            waiting: listed(Shelf::Waiting),
            refused: (self.record().refusal(&work.finished())).map(design::sentence),
            sending: self.acting.is_some(),
            asks_again,
        }
    }

    pub(crate) fn settle_front(&mut self, cx: &mut Context<Self>) {
        if self.work_page() != Some(Page::Everyones) {
            return tell(&self.front, cx, Front::rest);
        }
        let read = self.front_read();
        tell(&self.front, cx, |front, cx| front.told(read, cx));
    }

    fn leave_the_page(&mut self, subject: String, cx: &mut Context<Self>) {
        tell(&self.walked, cx, |walked, cx| {
            walked.moved(List::Everyones, Stand::default(), cx);
        });
        self.enter_work(subject, cx);
    }

    pub(crate) fn front_wants(&mut self, wants: &Wants, cx: &mut Context<Self>) {
        match wants {
            Wants::Open(key) => self.leave_the_page(key.clone(), cx),
            Wants::At(conversation) => {
                let about = self.work().about(*conversation);
                let title = self.front().thing(*conversation);
                tell(&self.work, cx, |work, _| {
                    work.opened_as(about.clone(), title)
                });
                self.leave_the_page(about.key(), cx);
            }
            Wants::Retry(thread) => self.converse(Op::Retry { thread: *thread }, cx),
            Wants::More(shelf) => self.work_shelf_more(*shelf, cx),
            Wants::Unfold(shelf) => tell(&self.work, cx, |work, cx| work.unfold(*shelf, cx)),
            Wants::Person(person) => tell(&self.work, cx, |work, cx| work.tell_of(*person, cx)),
            Wants::Hour(began) => tell(&self.work, cx, |work, cx| {
                work.tell_the_hour(*began, cx);
            }),
            Wants::Answers => self.record_again(cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::first_words;

    #[test]
    fn why_it_stopped_is_said_first_and_a_providers_own_answer_is_kept_behind_it() {
        let refused = "the model refused the request (400): {\"type\":\"error\"}";
        let (said, whole) = first_words(refused);
        assert_eq!(said, "The model refused the request (400)");
        assert_eq!(whole.as_deref(), Some(refused));
        let (said, whole) = first_words("no answer to it is coming");
        assert_eq!((said.as_str(), whole), ("No answer to it is coming", None));
        let (said, whole) = first_words("{\"type\":\"error\"}");
        assert_eq!((said.as_str(), whole), ("{\"type\":\"error\"}", None));
    }
}
