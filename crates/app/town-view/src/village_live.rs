//! The village as the page paints it: every agent placed where its own record says, and what the
//! one the walker stands by offers.
use view::Seat;
use view::prelude::*;

use crate::directory::{self, Agent, Bound};
use crate::navigation::Talk;
use crate::residents::{self, Records};
use crate::village::{Key, Point};
use crate::village_ui::Resident;
use crate::{Town, resident_seats};

const PLACES: usize = 3;

#[derive(Default)]
pub(crate) struct Live {
    agents: Reread<Vec<Agent>>,
    records: Reread<Records>,
    /// The program whose rooms an agent is met in.
    pub(crate) rooms: Seat,
    near: Near,
}

// The agent the walker stands by, and the conversations it may be met in.
#[derive(Default)]
struct Near {
    agent: Option<u64>,
    bound: Loadable<Vec<Bound>>,
}

impl Town {
    pub(crate) fn follow_village(&mut self, cx: &mut Context<Self>) {
        let signed_in = self.runtime.session.account.is_some();
        let unasked = signed_in && self.runtime.stay.village.agents.is_idle();
        if unasked {
            self.read_agents(cx);
            cx.follow_seat(
                self,
                rooms_trait::NAME,
                |town| &mut town.runtime.stay.village.rooms,
                |_, _| {},
            );
        }
    }

    pub(crate) fn read_agents(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |town| &mut town.runtime.stay.village.agents,
            |_, reading| directory::agents(reading.host()),
            Self::read_agents,
            Self::read_records,
        );
    }

    fn read_records(&mut self, cx: &mut Context<Self>) {
        let village = &self.runtime.stay.village;
        if let Some(refusal) = village.agents.failed().or(village.agents.refused()) {
            cx.log_refused("the village's agents", refusal);
        }
        let Some(agents) = village.agents.ready().cloned() else {
            return;
        };
        self.assemble();
        cx.reread_then(
            self,
            |town| &mut town.runtime.stay.village.records,
            move |_, reading| residents::records(reading.host(), agents),
            Self::read_records,
            |town, cx| {
                let records = &town.runtime.stay.village.records;
                if let Some(refusal) = records.failed().or(records.refused()) {
                    cx.log_refused("the residents' records", refusal);
                }
                town.assemble();
            },
        );
    }

    fn assemble(&mut self) {
        let village = &self.runtime.stay.village;
        let Some(agents) = village.agents.ready() else {
            return;
        };
        let rows = agents
            .iter()
            .map(|agent| (agent.account, village.record(agent.account)))
            .collect();
        let plan = resident_seats::plan(&rows, &Default::default());
        self.runtime.stay.residents = agents
            .iter()
            .filter_map(|agent| {
                let (x, y) = plan.placements.get(&agent.account)?.slot.feet;
                Some(Resident {
                    key: Key::Agent(agent.account),
                    feet: Point::new(x, y),
                    name: format!("{} · #{}", agent.name, agent.account),
                })
            })
            .collect();
    }

    pub(crate) fn greeting(&self, account: u64) -> Option<String> {
        self.runtime.stay.village.record(account)?.greeting.clone()
    }

    pub(crate) fn read_bound(&mut self, cx: &mut Context<Self>) {
        let near = self.runtime.stay.proximity.selected();
        let agent = near.map(|Key::Agent(account)| *account);
        self.runtime.stay.village.near = Near {
            agent,
            bound: Loadable::Idle,
        };
        let Some((agent, me)) = agent.zip(self.runtime.session.account) else {
            return;
        };
        let bound = directory::bound(cx.host(), agent, me, PLACES);
        cx.load(self, bound, |town| {
            &mut town.runtime.stay.village.near.bound
        });
    }

    pub(crate) fn actions(&self, resident: &Resident) -> Vec<(String, Talk)> {
        let Key::Agent(account) = resident.key;
        let village = &self.runtime.stay.village;
        let near = Some(&village.near).filter(|near| near.agent == Some(account));
        let bound = near.and_then(|near| near.bound.ready());
        let places = bound.into_iter().flatten().map(|(id, at)| {
            let thread = at.thread().map(|root| root.to_string());
            let room = std::iter::once(at.resource.id.as_str());
            let place: Vec<&str> = room.chain(thread.as_deref()).collect();
            let label = say!(conversation_id_place, id, place = place.join("/"));
            (label, Talk::Room(at.clone()))
        });
        let direct = (say!(talk).to_owned(), Talk::Direct(account));
        std::iter::once(direct)
            .chain(places)
            .filter(|(_, talk)| self.link_of(talk).is_some())
            .collect()
    }

    pub(crate) fn link_of(&self, talk: &Talk) -> Option<String> {
        let session = &self.runtime.session;
        let rooms = self.runtime.stay.village.rooms.program()?;
        talk.link(&session.chain_id, session.account, rooms)
    }
}

impl Live {
    pub(crate) fn unread(&self) -> bool {
        self.agents.failed().or(self.agents.refused()).is_some()
    }

    fn record(&self, account: u64) -> Option<&crate::resident::Manifest> {
        self.records.ready()?.get(&account)?.as_ref().ok()?.as_ref()
    }
}

#[cfg(test)]
mod tests;
