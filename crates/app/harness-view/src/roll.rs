//! The agents harness runs, as the list and every page that names one read them. Each is a read of
//! its own, so the one that moved is the one read again; it is drawn again where a screen draws it
//! (`Drawn`) and a word of it moved, and `Moved` tells who rests on it without drawing it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use view::prelude::*;

use crate::lately;
use crate::read::{self, Card, Index, Rooms, Roster, Seated};
use crate::slot::Slot;
use crate::words::{last_moved, read_otherwise};

/// Whom the screen draws.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Drawn {
    #[default]
    Every,
    One(Option<u64>),
}

impl Drawn {
    fn shows(self, agent: u64) -> bool {
        match self {
            Self::Every => true,
            Self::One(one) => one == Some(agent),
        }
    }
}

/// An agent moved, whether or not the screen draws it.
pub(crate) struct Moved;

impl EventEmitter<Moved> for Roll {}

pub(crate) struct Roll {
    pub(crate) drawn: Drawn,
    pub(crate) roster: Loadable<Roster>,
    pub(crate) lately: lately::State,
    /// The newest head's time, which "ago" is counted from.
    pub(crate) now: u64,
    index: Slot<Index>,
    cards: BTreeMap<u64, Slot<Option<Card>>>,
    /// How many accounts of each provider an agent asks are ready.
    serving: BTreeMap<String, Slot<usize>>,
    /// Whether any provider is ready, which only an empty list asks.
    model_ready: Slot<bool>,
    reader: Option<u64>,
    rooms: Rooms,
}

impl Roll {
    pub(crate) fn of(rooms: Rooms, now: u64, reader: Option<u64>) -> Self {
        Self {
            drawn: Drawn::default(),
            roster: Loadable::Idle,
            lately: lately::State::default(),
            now,
            index: Slot::default(),
            cards: BTreeMap::new(),
            serving: BTreeMap::new(),
            model_ready: Slot::default(),
            reader,
            rooms,
        }
    }

    pub(crate) fn read_by(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        self.reader = reader;
        if let Some(roster) = self.roster.ready_mut() {
            roster.read_by(reader);
            cx.notify();
        }
    }

    /// Asks for each part of the roster that nothing stands for.
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.roster.failed().is_some() {
            self.roster = Loadable::Idle;
            cx.notify();
        }
        if self.model_ready.refused.is_some() {
            self.model_ready = Slot::default();
        }
        if !self.index.stands() {
            let rooms = self.rooms.clone();
            self.index.follows = Some(cx.keep(
                move |_: &mut Self, reading| read::index(reading.host(), rooms.clone()),
                |roll, read, cx| {
                    roll.index.land(read);
                    roll.follow_cards(cx);
                },
            ));
        }
        self.follow_cards(cx);
    }

    fn follow_cards(&mut self, cx: &mut Context<Self>) {
        let index = self.index.read.iter();
        let agents: BTreeSet<u64> = index
            .flat_map(|index| &index.agents)
            .map(|seated| seated.agent)
            .collect();
        self.cards.retain(|agent, _| agents.contains(agent));
        for agent in agents {
            let card = self.cards.entry(agent).or_default();
            if card.stands() {
                continue;
            }
            let rooms = self.rooms.clone();
            card.follows = Some(cx.keep(
                move |_: &mut Self, reading| read::card(reading.host(), rooms.clone(), agent),
                move |roll, read, cx| roll.card_landed(agent, read, cx),
            ));
        }
        self.follow_serving(cx);
        self.lay(cx);
    }

    fn follow_serving(&mut self, cx: &mut Context<Self>) {
        let cards = self.cards.values();
        let cards = cards.filter_map(|card| card.read.as_ref()?.as_ref());
        let providers: BTreeSet<String> = cards.filter_map(Card::asks).map(str::to_owned).collect();
        self.serving
            .retain(|provider, _| providers.contains(provider));
        for provider in providers {
            let serving = self.serving.entry(provider.clone()).or_default();
            if serving.stands() {
                continue;
            }
            let asked = provider.clone();
            serving.follows = Some(cx.keep(
                move |_: &mut Self, reading| read::served(reading.host(), asked.clone()),
                move |roll, read, cx| {
                    if let Some(serving) = roll.serving.get_mut(&provider) {
                        serving.land(read);
                        roll.lay(cx);
                    }
                },
            ));
        }
    }

    fn card_landed(
        &mut self,
        agent: u64,
        read: Result<Option<Card>, Error>,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.cards.get_mut(&agent) else {
            return;
        };
        if !card.land(read) {
            return;
        }
        self.follow_serving(cx);
        let card = self.seated(agent).and_then(|seated| self.card(seated));
        let moved = match (self.roster.ready_mut(), card) {
            (Some(roster), Some(Some(card))) => roster.takes(card, self.now),
            _ => None,
        };
        match moved {
            Some(true) => {
                self.lately_due(cx);
                cx.emit(Moved);
                if self.drawn.shows(agent) {
                    cx.notify();
                }
            }
            Some(false) => {}
            None => self.lay(cx),
        }
    }

    fn seated(&self, agent: u64) -> Option<&Seated> {
        let agents = &self.index.read.as_ref()?.agents;
        agents.iter().find(|seated| seated.agent == agent)
    }

    /// An agent as it is drawn, once all that is said of it is read: `Some(None)` where harness runs
    /// it no more.
    fn card(&self, seated: &Seated) -> Option<Option<Rc<Card>>> {
        let Some(card) = self.cards.get(&seated.agent)?.read.as_ref()? else {
            return Some(None);
        };
        let serving = match card.asks() {
            Some(provider) => Some(*self.serving.get(provider)?.read.as_ref()?),
            None => None,
        };
        let failing = &self.index.read.as_ref()?.failing;
        let its = failing
            .iter()
            .filter(|failing| failing.agent == seated.agent);
        Some(Some(Rc::new(Card {
            name: seated.name.clone(),
            note: seated.note,
            failing: its.cloned().collect(),
            serving,
            ..card.clone()
        })))
    }

    fn model_ready(&mut self, cx: &mut Context<Self>) -> Option<bool> {
        if self.model_ready.follows.is_none() {
            self.model_ready.follows = Some(cx.keep(
                |_: &mut Self, reading| read::model_ready(reading.host()),
                |roll, read, cx| {
                    roll.model_ready.land(read);
                    roll.lay(cx);
                },
            ));
        }
        self.model_ready.read
    }

    fn agents(&self) -> Option<Vec<Rc<Card>>> {
        let agents = &self.index.read.as_ref()?.agents;
        if self.cards.values().any(|card| card.read.is_none()) {
            return None;
        }
        let cards = agents.iter().map(|seated| self.card(seated));
        let cards: Vec<Option<Rc<Card>>> = cards.collect::<Option<_>>()?;
        Some(cards.into_iter().flatten().collect())
    }

    /// The whole roster, once every part of it is read; what stood before stands until then.
    fn lay(&mut self, cx: &mut Context<Self>) {
        let Some(agents) = self.agents() else {
            return self.refused(cx);
        };
        let model_ready = match agents.is_empty() {
            true => self.model_ready(cx),
            false => {
                self.model_ready = Slot::default();
                Some(true)
            }
        };
        let Some(model_ready) = model_ready else {
            return self.refused(cx);
        };
        let roster = Roster::of(agents, self.reader, model_ready);
        if self.roster.ready() != Some(&roster) {
            self.roster = Loadable::Ready(roster);
            cx.emit(Moved);
            cx.notify();
        }
        self.lately_due(cx);
    }

    /// A roster that never was is refused as any part of it is.
    fn refused(&mut self, cx: &mut Context<Self>) {
        let is_waited_for = self.roster.ready().is_none() && self.roster.failed().is_none();
        if let Some(refusal) = self.refusal().filter(|_| is_waited_for) {
            self.roster = Loadable::Failed(refusal);
            cx.notify();
        }
    }

    fn refusal(&self) -> Option<Error> {
        let cards = self.cards.values().map(|card| &card.refused);
        let serving = self.serving.values().map(|serving| &serving.refused);
        let of_all = [&self.index.refused, &self.model_ready.refused];
        let mut refused = of_all.into_iter().chain(cards).chain(serving).flatten();
        refused.next().cloned()
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.now, tip);
        self.lately_due(cx);
        if self.drawn != Drawn::Every {
            return;
        }
        let cards = self.roster.ready().into_iter().flat_map(Roster::cards);
        let mut moved = cards.filter_map(last_moved);
        if moved.any(|then| read_otherwise(was, tip, then)) {
            cx.notify();
        }
    }
}
