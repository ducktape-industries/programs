//! The village as the page paints it: every agent placed where its own record says, and what the
//! one the walker stands by offers.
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
    near: Option<u64>,
    bound: Loadable<Vec<Bound>>,
}

impl Town {
    pub(crate) fn clear_village(&mut self) {
        self.runtime.village = Live::default();
        self.runtime.residents.clear();
        self.runtime.proximity.clear();
    }

    pub(crate) fn follow_village(&mut self, cx: &mut Context<Self>) {
        let signed_in = self.runtime.session.account.is_some();
        let unasked = signed_in && self.runtime.village.agents.is_idle();
        if unasked {
            self.read_agents(cx);
        }
    }

    pub(crate) fn read_agents(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |town| &mut town.runtime.village.agents,
            |_, reading| directory::agents(reading.host()),
            Self::read_agents,
            Self::read_records,
        );
    }

    fn read_records(&mut self, cx: &mut Context<Self>) {
        let village = &self.runtime.village;
        if let Some(refusal) = village.agents.failed().or(village.agents.refused()) {
            cx.log_refused("the village's agents", refusal);
        }
        let Some(agents) = village.agents.ready().cloned() else {
            return;
        };
        self.assemble(cx);
        cx.reread_then(
            self,
            |town| &mut town.runtime.village.records,
            move |_, reading| residents::records(reading.host(), agents),
            Self::read_records,
            |town, cx| {
                let records = &town.runtime.village.records;
                if let Some(refusal) = records.failed().or(records.refused()) {
                    cx.log_refused("the residents' records", refusal);
                }
                town.assemble(cx);
            },
        );
    }

    fn assemble(&mut self, cx: &mut Context<Self>) {
        let village = &self.runtime.village;
        let Some(agents) = village.agents.ready() else {
            return;
        };
        let rows = agents
            .iter()
            .map(|agent| (agent.account, village.record(agent.account)))
            .collect();
        let plan = resident_seats::plan(&rows, &Default::default());
        self.runtime.residents = agents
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
        self.refresh_proximity(cx);
    }

    pub(crate) fn greeting(&self, account: u64) -> Option<String> {
        self.runtime.village.record(account)?.greeting.clone()
    }

    pub(crate) fn read_bound(&mut self, cx: &mut Context<Self>) {
        let near = self.runtime.proximity.selected();
        let near = near.map(|Key::Agent(account)| *account);
        self.runtime.village.near = near;
        self.runtime.village.bound = Loadable::Idle;
        let Some(agent) = near else { return };
        let session = &self.runtime.session;
        let (chain, account) = (session.chain_id.clone(), session.account);
        let leads = move |place: &str| {
            let talk = Talk::Place(place.to_owned());
            talk.link(&chain, account).is_some()
        };
        let bound = directory::bound(cx.host(), agent, PLACES, leads);
        cx.load(self, bound, |town| &mut town.runtime.village.bound);
    }

    pub(crate) fn actions(&self, resident: &Resident) -> Vec<(String, Talk)> {
        let Key::Agent(account) = resident.key;
        let (village, session) = (&self.runtime.village, &self.runtime.session);
        let leads =
            |(_, talk): &(String, Talk)| talk.link(&session.chain_id, session.account).is_some();
        let bound = village.bound.ready();
        let bound = bound.filter(|_| village.near == Some(account));
        let places = bound.into_iter().flatten().map(|(id, place)| {
            let label = format!("Conversation {id} · {place}");
            (label, Talk::Place(place.clone()))
        });
        let direct = ("Talk".to_owned(), Talk::Direct(account));
        std::iter::once(direct)
            .filter(leads)
            .chain(places)
            .collect()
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
