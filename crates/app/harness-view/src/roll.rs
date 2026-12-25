//! The agents harness runs, as the screens read them. A screen rests on every agent or on one, and none
//! but those are asked of. What each does now is a read of its own, drawn again where a screen draws the
//! agent and a word of it moved; `Moved` tells who rests on it without drawing it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use harness_contract::AgentNow;
use view::prelude::*;

use crate::lately;
use crate::read::{self, Card, Index, Rooms, Roster, Seated};
use crate::slot::Slot;
use crate::words::{last_moved, read_otherwise};

/// Every agent, or the one a page is of once that is known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Whom {
    Every,
    One(Option<u64>),
}

impl Whom {
    pub(crate) fn holds(self, agent: u64) -> bool {
        match self {
            Self::Every => true,
            Self::One(one) => one == Some(agent),
        }
    }

    fn is_known(self) -> bool {
        self != Self::One(None)
    }
}

/// An agent moved, whether or not the screen draws it.
pub(crate) struct Moved;

impl EventEmitter<Moved> for Roll {}

pub(crate) struct Roll {
    pub(crate) drawn: Whom,
    rests_on: Whom,
    pub(crate) roster: Loadable<Roster>,
    pub(crate) lately: lately::State,
    /// The newest head's time, which "ago" is counted from.
    pub(crate) now: u64,
    index: Slot<Index>,
    index_is_of: Whom,
    doing: BTreeMap<u64, Slot<AgentNow>>,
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
            drawn: Whom::Every,
            rests_on: Whom::One(None),
            roster: Loadable::Idle,
            lately: lately::State::default(),
            now,
            index: Slot::default(),
            index_is_of: Whom::One(None),
            doing: BTreeMap::new(),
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

    pub(crate) fn rest_on(&mut self, whom: Whom, cx: &mut Context<Self>) {
        if self.rests_on == whom {
            return;
        }
        self.rests_on = whom;
        self.roster = Loadable::Idle;
        cx.notify();
        self.read(cx);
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
        if self.rests_on.is_known() {
            self.follow_index(cx);
            self.follow_agents(cx);
        }
    }

    fn follow_index(&mut self, cx: &mut Context<Self>) {
        let holds_them = self.index_is_of == Whom::Every || self.index_is_of == self.rests_on;
        if !holds_them {
            self.index = Slot::default();
            self.index_is_of = self.rests_on;
        }
        if self.index.stands() {
            return;
        }
        let (rooms, whom) = (self.rooms.clone(), self.index_is_of);
        self.index.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::index(reading.host(), rooms.clone(), whom),
            |roll, read, cx| {
                roll.index.land(read);
                roll.follow_agents(cx);
            },
        ));
    }

    fn seated(&self) -> Option<impl Iterator<Item = &Seated>> {
        let index = self.index.read.as_ref();
        let agents = index.filter(|_| self.rests_on.is_known())?.agents.iter();
        Some(agents.filter(|seated| self.rests_on.holds(seated.agent)))
    }

    fn follow_agents(&mut self, cx: &mut Context<Self>) {
        if !self.rests_on.is_known() {
            return;
        }
        let agents: BTreeSet<u64> = match self.rests_on {
            Whom::Every => {
                let seated = self.seated().into_iter().flatten();
                seated.map(|seated| seated.agent).collect()
            }
            Whom::One(one) => one.into_iter().collect(),
        };
        for (agent, doing) in &mut self.doing {
            if !agents.contains(agent) {
                doing.rest();
            }
        }
        for agent in agents {
            let doing = self.doing.entry(agent).or_default();
            if doing.stands() {
                continue;
            }
            let rooms = self.rooms.clone();
            doing.follows = Some(cx.keep(
                move |_: &mut Self, reading| read::doing(reading.host(), rooms.clone(), agent),
                move |roll, read, cx| roll.doing_landed(agent, read, cx),
            ));
        }
        self.follow_serving(cx);
        self.lay(cx);
    }

    fn follow_serving(&mut self, cx: &mut Context<Self>) {
        let seated = self.seated().into_iter().flatten();
        let providers = seated.filter_map(Seated::asks).map(str::to_owned);
        let providers: BTreeSet<String> = providers.collect();
        for (provider, serving) in &mut self.serving {
            if !providers.contains(provider) {
                serving.rest();
            }
        }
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

    fn doing_landed(&mut self, agent: u64, read: Result<AgentNow, Error>, cx: &mut Context<Self>) {
        let Some(doing) = self.doing.get_mut(&agent) else {
            return;
        };
        if !doing.land(read) {
            return;
        }
        let card = self.card_of(agent);
        let moved = match (self.roster.ready_mut(), card) {
            (Some(roster), Some(card)) => roster.takes(card, self.now),
            _ => None,
        };
        match moved {
            Some(true) => {
                self.lately_due(cx);
                cx.emit(Moved);
                if self.drawn.holds(agent) {
                    cx.notify();
                }
            }
            Some(false) => {}
            None => self.lay(cx),
        }
    }

    fn card_of(&self, agent: u64) -> Option<Rc<Card>> {
        let mut seated = self.seated()?;
        self.card(seated.find(|seated| seated.agent == agent)?)
    }

    fn card(&self, seated: &Seated) -> Option<Rc<Card>> {
        let now = self.doing.get(&seated.agent)?.read.as_ref()?;
        let serving = match seated.asks() {
            Some(provider) => Some(*self.serving.get(provider)?.read.as_ref()?),
            None => None,
        };
        let failing = self.index.read.as_ref()?.failing.iter();
        let failing = failing.filter(|failing| failing.agent == seated.agent);
        Some(Rc::new(Card {
            name: seated.name.clone(),
            setup: seated.setup.clone(),
            last_time: now.last_time,
            newest: now.newest.clone(),
            asking: now.asking.clone(),
            failing: failing.cloned().collect(),
            serving,
            under_way: now.under_way.clone(),
            note: seated.note,
        }))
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
        let cards = self.seated()?.map(|seated| self.card(seated));
        cards.collect()
    }

    /// The whole roster, once every part of it is read; what stood before stands until then.
    fn lay(&mut self, cx: &mut Context<Self>) {
        let Some(agents) = self.agents() else {
            return self.refused(cx);
        };
        let there_is_none = self.rests_on == Whom::Every && agents.is_empty();
        let model_ready = match there_is_none {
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
        let doing = self.doing.values().map(|doing| &doing.refused);
        let serving = self.serving.values().map(|serving| &serving.refused);
        let of_all = [&self.index.refused, &self.model_ready.refused];
        let mut refused = of_all.into_iter().chain(doing).chain(serving).flatten();
        refused.next().cloned()
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.now, tip);
        self.lately_due(cx);
        if self.drawn != Whom::Every {
            return;
        }
        let cards = self.roster.ready().into_iter().flat_map(Roster::cards);
        let mut moved = cards.filter_map(last_moved);
        if moved.any(|then| read_otherwise(was, tip, then)) {
            cx.notify();
        }
    }
}
