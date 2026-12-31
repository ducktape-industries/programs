//! The agents harness runs, as the screens read them. A screen rests on every agent or on one, and none
//! but those are asked of. What each does now is a read of its own, drawn again where a screen draws the
//! agent and a word of it moved; `Moved` tells who rests on it without drawing it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use harness_contract::{AgentNow, ListedSetup, Serving, ServingOf, WorkNow};
use view::prelude::*;
use working_view::Doing;

use crate::lately;
use crate::read::{self, Card, Rooms, Roster, Working, names_a_provider};
use crate::slot::Slot;
use crate::stats::Failing;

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
    pub(crate) external: Reread<Vec<identity_role::Known>>,
    pub(crate) lately: lately::State,
    /// The newest head's time, which "ago" is counted from.
    pub(crate) now: u64,
    /// The agents `read_of` names, and those of them whose model asks go unanswered.
    setups: Slot<Vec<ListedSetup>>,
    failing: Slot<Vec<Failing>>,
    read_of: Whom,
    called: Slot<BTreeMap<u64, String>>,
    called_of: BTreeSet<u64>,
    doing: BTreeMap<u64, Slot<AgentNow>>,
    everyone_at_work: Slot<Vec<WorkNow>>,
    turns: Slot<BTreeMap<u64, Doing>>,
    turns_of: Vec<u64>,
    settles: bool,
    /// Whether each agent would be answered if it were asked something new, and each conversation of
    /// `asks_about` if it were asked on.
    serving: BTreeMap<ServingOf, Slot<Option<Serving>>>,
    /// Whether any provider is ready, which only an empty list asks.
    model_ready: Slot<bool>,
    reader: Option<u64>,
    rooms: Rooms,
}

impl Roll {
    pub(crate) fn of(rooms: Rooms, now: u64, reader: Option<u64>, cx: &mut Context<Self>) -> Self {
        let mut roll = Self {
            drawn: Whom::Every,
            rests_on: Whom::One(None),
            roster: Loadable::Idle,
            external: Reread::default(),
            lately: lately::State::default(),
            now,
            setups: Slot::default(),
            failing: Slot::default(),
            read_of: Whom::One(None),
            called: Slot::default(),
            called_of: BTreeSet::new(),
            doing: BTreeMap::new(),
            everyone_at_work: Slot::default(),
            turns: Slot::default(),
            turns_of: Vec::new(),
            settles: false,
            serving: BTreeMap::new(),
            model_ready: Slot::default(),
            reader,
            rooms,
        };
        roll.follow_the_work(cx);
        roll
    }

    pub(crate) fn read_by(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        self.reader = reader;
        self.external = Reread::default();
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
        if self.turns.refused.is_some() {
            self.turns_of.clear();
        }
        self.follow_the_work(cx);
        if self.rests_on.is_known() {
            self.follow_setups(cx);
            self.follow_failing(cx);
            self.follow_agents(cx);
        }
    }

    pub(crate) fn follow_external(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.filter(|_| self.drawn == Whom::Every) else {
            self.external = Reread::default();
            return;
        };
        if !self.external.is_idle() {
            return;
        }
        self.read_external(reader, cx);
    }

    pub(crate) fn try_external(&mut self, cx: &mut Context<Self>) {
        if let Some(reader) = self.reader.filter(|_| self.drawn == Whom::Every) {
            self.external.try_anew();
            self.read_external(reader, cx);
        }
    }

    fn read_external(&mut self, reader: u64, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |roll| &mut roll.external,
            move |_, reading| read::external(reading.host(), reader),
            move |roll, cx| roll.read_external(reader, cx),
        );
    }

    pub(crate) fn unlisted(&self, roster: &Roster) -> Vec<&identity_role::Known> {
        self.external
            .ready()
            .into_iter()
            .flatten()
            .filter(|agent| roster.card(agent.number).is_none())
            .collect()
    }

    fn follow_setups(&mut self, cx: &mut Context<Self>) {
        let holds_them = self.read_of == Whom::Every || self.read_of == self.rests_on;
        if !holds_them {
            self.setups = Slot::default();
            self.failing = Slot::default();
            self.read_of = self.rests_on;
        }
        if self.setups.stands() {
            return;
        }
        let whom = self.read_of;
        self.setups.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::setups(reading.host(), whom),
            |roll, read, cx| {
                roll.setups.land(read);
                roll.follow_agents(cx);
            },
        ));
    }

    fn follow_failing(&mut self, cx: &mut Context<Self>) {
        if self.failing.stands() {
            return;
        }
        let (rooms, whom) = (self.rooms.clone(), self.read_of);
        self.failing.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::failing(reading.host(), rooms.clone(), whom),
            |roll, read, cx| {
                if roll.failing.land(read) {
                    roll.follow_serving(cx);
                    roll.lay(cx);
                }
            },
        ));
    }

    fn follow_names(&mut self, agents: &BTreeSet<u64>, cx: &mut Context<Self>) {
        let is_asked = self.called.stands() && agents.is_subset(&self.called_of);
        if is_asked || agents.is_empty() {
            return;
        }
        let agents = agents.clone();
        self.called_of = agents.clone();
        self.called.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::called(reading.host(), agents.clone()),
            |roll, read, cx| {
                if roll.called.land(read) {
                    roll.lay(cx);
                }
            },
        ));
    }

    fn seated(&self) -> Option<impl Iterator<Item = &ListedSetup>> {
        let setups = self.setups.read.as_ref();
        let agents = setups.filter(|_| self.rests_on.is_known())?.iter();
        Some(agents.filter(|setup| self.rests_on.holds(setup.agent)))
    }

    fn follow_agents(&mut self, cx: &mut Context<Self>) {
        if !self.rests_on.is_known() {
            return;
        }
        let seated = self.seated().into_iter().flatten();
        let agents: BTreeSet<_> = seated.map(|setup| setup.agent).collect();
        self.follow_names(&agents, cx);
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
        self.follow_turns_soon(cx);
        self.lay(cx);
    }

    fn follow_the_work(&mut self, cx: &mut Context<Self>) {
        if self.everyone_at_work.stands() {
            return;
        }
        self.everyone_at_work.follows = Some(cx.keep(
            |_: &mut Self, reading| read::everyone_at_work(reading.host()),
            Self::work_landed,
        ));
    }

    fn at_work(&self) -> impl Iterator<Item = &WorkNow> {
        self.everyone_at_work.read.iter().flatten()
    }

    fn work_landed(&mut self, read: Result<Vec<WorkNow>, Error>, cx: &mut Context<Self>) {
        let before = self.everyone_at_work.read.clone().unwrap_or_default();
        if !self.everyone_at_work.land(read) {
            return;
        }
        self.follow_serving(cx);
        let worked = before.iter().map(|one| one.conversation);
        if !worked.eq(self.at_work().map(|one| one.conversation)) {
            cx.emit(Moved);
        }
        if self.roster.ready().is_none() {
            self.follow_turns_soon(cx);
            return self.lay(cx);
        }
        let agents = before.iter().chain(self.at_work()).map(|one| one.agent);
        let agents: BTreeSet<u64> = agents.filter(|agent| self.rests_on.holds(*agent)).collect();
        for agent in agents {
            self.stands_anew(agent, cx);
        }
    }

    fn asks_no_model(&self, one: &WorkNow) -> bool {
        let now = self.doing.get(&one.agent);
        let now = now.and_then(|doing| doing.read.as_ref());
        now.is_some_and(|now| {
            let mut asking = now.asking.iter();
            !asking.any(|said| said.thread.id == one.conversation)
        })
    }

    fn follow_turns_soon(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settles, true) {
            return;
        }
        cx.once_all_landed(|roll, cx| {
            roll.settles = false;
            roll.follow_turns(cx);
        })
        .detach();
    }

    fn follow_turns(&mut self, cx: &mut Context<Self>) {
        let mut each = self.doing.values();
        if each.any(|doing| doing.follows.is_some() && !doing.is_heard()) {
            return;
        }
        let works = self.at_work().filter(|one| self.rests_on.holds(one.agent));
        let works: Vec<WorkNow> = works
            .filter(|one| self.asks_no_model(one))
            .cloned()
            .collect();
        let turns_of: Vec<u64> = works.iter().map(|one| one.conversation).collect();
        if self.turns_of == turns_of {
            return;
        }
        self.turns_of = turns_of;
        if works.is_empty() {
            self.turns = Slot::default();
            return;
        }
        let rooms = self.rooms.clone();
        self.turns.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::turns(reading.host(), rooms.clone(), works.clone()),
            |roll, read, cx| {
                if roll.turns.land(read) {
                    roll.lay(cx);
                }
            },
        ));
    }

    pub(crate) fn is_at_work(&self, conversation: u64) -> bool {
        self.at_work().any(|one| one.conversation == conversation)
    }

    /// The conversations of an agent that are asked about each by itself, since one may go on where no
    /// new one begins, and the other way about: those that stopped, and, where nobody takes a new one,
    /// those at work.
    fn asks_about(&self, seated: &ListedSetup) -> BTreeSet<u64> {
        if !names_a_provider(seated) {
            return BTreeSet::new();
        }
        let anew = self.serving.get(&ServingOf::Agent(seated.agent));
        let anew = anew.and_then(|serving| serving.read.as_ref()?.as_ref());
        let takes_no_new_one = anew.is_some_and(|serving| serving.held.is_some());
        let at_work = self.at_work().filter(|_| takes_no_new_one);
        let at_work = at_work.filter(|one| one.agent == seated.agent);
        let at_work = at_work.map(|one| one.conversation);
        let failing = self.failing.read.iter().flatten();
        let stopped = failing.filter(|one| one.agent == seated.agent && !one.goes_on);
        let stopped = stopped.map(|one| one.error.thread);
        at_work.chain(stopped).collect()
    }

    fn follow_serving(&mut self, cx: &mut Context<Self>) {
        let seated = self.seated().into_iter().flatten();
        let seated = seated.filter(|seated| names_a_provider(seated));
        let turns = seated.flat_map(|seated| {
            let agent = seated.agent;
            let on = self.asks_about(seated).into_iter();
            let on = on.map(ServingOf::Conversation);
            let turns = [ServingOf::Agent(agent)].into_iter().chain(on);
            turns.map(move |turn| (turn, agent))
        });
        let turns: BTreeMap<ServingOf, u64> = turns.collect();
        for (turn, serving) in &mut self.serving {
            if !turns.contains_key(turn) {
                serving.rest();
            }
        }
        for (turn, agent) in turns {
            let serving = self.serving.entry(turn).or_default();
            if serving.stands() {
                continue;
            }
            serving.follows = Some(cx.keep(
                move |_: &mut Self, reading| read::serving(reading.host(), turn),
                move |roll, read, cx| {
                    let serving = roll.serving.get_mut(&turn);
                    if serving.is_some_and(|serving| serving.land(read)) {
                        roll.follow_serving(cx);
                        roll.stands_anew(agent, cx);
                    }
                },
            ));
        }
    }

    fn doing_landed(&mut self, agent: u64, read: Result<AgentNow, Error>, cx: &mut Context<Self>) {
        let Some(doing) = self.doing.get_mut(&agent) else {
            return;
        };
        if doing.land(read) {
            self.stands_anew(agent, cx);
        }
    }

    fn stands_anew(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.follow_turns_soon(cx);
        let card = self.card_of(agent);
        let moved = match (self.roster.ready_mut(), card) {
            (Some(roster), Some(card)) => roster.takes(card),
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

    fn card(&self, seated: &ListedSetup) -> Option<Rc<Card>> {
        let name = self.called.read.as_ref()?.get(&seated.agent)?;
        let now = self.doing.get(&seated.agent)?.read.as_ref()?;
        let at_work = self.everyone_at_work.read.as_ref()?.iter();
        let at_work = at_work.filter(|one| one.agent == seated.agent);
        let at_work = at_work.map(|one| {
            let does = self.turns.read.as_ref().filter(|_| self.asks_no_model(one));
            Working {
                now: one.clone(),
                does: does.and_then(|does| does.get(&one.conversation)).cloned(),
            }
        });
        let serving = match names_a_provider(seated) {
            true => {
                let anew = self.serving.get(&ServingOf::Agent(seated.agent))?;
                anew.read.clone()?
            }
            false => None,
        };
        let mut serving_in = BTreeMap::new();
        for conversation in self.asks_about(seated) {
            let on = self.serving.get(&ServingOf::Conversation(conversation))?;
            serving_in.extend(on.read.clone()?.map(|serving| (conversation, serving)));
        }
        let failing = self.failing.read.as_ref()?.iter();
        let failing = failing.filter(|failing| failing.agent == seated.agent);
        Some(Rc::new(Card {
            name: name.clone(),
            setup: seated.clone(),
            last_time: now.last_time,
            newest: now.newest.clone(),
            asking: now.asking.clone(),
            at_work: at_work.collect(),
            failing: failing.cloned().collect(),
            serving,
            serving_in,
            under_way: now.under_way.clone(),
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
        let of_all = [
            &self.setups.refused,
            &self.failing.refused,
            &self.called.refused,
            &self.everyone_at_work.refused,
            &self.model_ready.refused,
        ];
        let mut refused = of_all.into_iter().chain(doing).chain(serving).flatten();
        refused.next().cloned()
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.now = tip;
        self.lately_due(cx);
    }
}
