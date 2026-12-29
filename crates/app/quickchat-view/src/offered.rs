//! Whom the reader may ask: the first page of the agents that answer them, and past it the agent
//! they picked and those a typed name finds.
use harness_contract::{AskableAgent, PageRequest, ask};
use view::prelude::*;

use crate::Quickchats;
use crate::agent::Pick;

#[derive(Default)]
pub(crate) struct Offered {
    first: Reread<First>,
    picked: Reread<(u64, Option<AskableAgent>)>,
    found: Reread<(String, Vec<AskableAgent>)>,
    pub(crate) finder: TextField,
}

#[derive(PartialEq)]
struct First {
    agents: Vec<AskableAgent>,
    goes_on: bool,
}

/// What the choice of an agent lists.
pub(crate) enum Listed<'a> {
    Reading,
    Refused(&'a Error),
    Agents(Vec<&'a AskableAgent>),
}

impl Offered {
    pub(crate) fn is_nobody(&self) -> bool {
        (self.first.ready()).is_some_and(|first| first.agents.is_empty() & !first.goes_on)
    }

    /// Whether there is another agent to pick than the one the question goes to anyway.
    pub(crate) fn is_a_choice(&self) -> bool {
        (self.first.ready()).is_some_and(|first| first.goes_on | (first.agents.len() > 1))
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        self.first.failed()
    }

    /// Whether more agents answer the reader than the first page lists, so a name is typed for them.
    pub(crate) fn goes_on(&self) -> bool {
        self.first.ready().is_some_and(|first| first.goes_on)
    }

    fn first_page(&self) -> &[AskableAgent] {
        let first = self.first.ready();
        first
            .map(|first| first.agents.as_slice())
            .unwrap_or_default()
    }

    fn picked_agent(&self) -> Option<&AskableAgent> {
        self.picked.ready().and_then(|(_, agent)| agent.as_ref())
    }

    pub(crate) fn named(&self, agent: u64) -> Option<&AskableAgent> {
        let found = self.found.ready().into_iter();
        let found = found.flat_map(|(_, agents)| agents);
        (self.first_page().iter())
            .chain(self.picked_agent())
            .chain(found)
            .find(|listed| listed.agent == agent)
    }

    fn typed(&self) -> Option<String> {
        let typed = self.finder.text().trim().to_owned();
        (self.goes_on() & !typed.is_empty()).then_some(typed)
    }

    /// Whether what is typed is asked of the network, and not found in what is listed.
    pub(crate) fn is_sought(&self) -> bool {
        self.typed().is_some()
    }

    pub(crate) fn listed(&self) -> Listed<'_> {
        if self.typed().is_none() {
            let first = self.first_page().iter();
            return Listed::Agents(self.picked_agent().into_iter().chain(first).collect());
        }
        match (self.found.ready(), self.found.failed()) {
            (Some((_, found)), _) => Listed::Agents(found.iter().collect()),
            (None, Some(refused)) => Listed::Refused(refused),
            (None, None) => Listed::Reading,
        }
    }

    /// Whether what is listed is of the name typed, and not of the one before it.
    pub(crate) fn is_answered(&self) -> bool {
        self.typed().is_none_or(|typed| {
            let found = self.found.ready();
            found.is_some_and(|(asked, _)| *asked == typed)
        })
    }

    pub(crate) fn find_again(&mut self) {
        self.found = Reread::default();
    }

    fn is_past_the_first_page(&self, agent: u64) -> bool {
        self.goes_on() && !self.first_page().iter().any(|listed| listed.agent == agent)
    }

    fn is_told_of(&self, picked: u64) -> bool {
        let is_answered = (self.picked.ready()).is_some_and(|(asked, _)| *asked == picked);
        is_answered || self.picked.failed().is_some()
    }
}

impl Quickchats {
    fn picked_past_the_first_page(&self) -> Option<u64> {
        let Pick::Read(Some(picked)) = self.picked.pick else {
            return None;
        };
        let is_past = self.offered.is_past_the_first_page(picked);
        is_past.then_some(picked)
    }

    fn awaits_the_picked(&self) -> bool {
        let past = self.picked_past_the_first_page();
        past.is_some_and(|past| !self.offered.is_told_of(past))
    }

    /// The agent the next question goes to: the one picked while it answers the reader, else the
    /// first listed; none until that is known.
    pub(crate) fn chosen(&self) -> Option<u64> {
        let Pick::Read(picked) = self.picked.pick else {
            return None;
        };
        let known = picked.and_then(|picked| self.offered.named(picked));
        if let Some(known) = known {
            return Some(known.agent);
        }
        let first = self.offered.first_page().first();
        first
            .filter(|_| !self.awaits_the_picked())
            .map(|first| first.agent)
    }

    pub(crate) fn follow_offered(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.account else {
            return;
        };
        let first_page = || PageRequest {
            after: None,
            limit: None,
        };
        let page = first_page();
        cx.stand(
            self,
            |view| &mut view.offered.first,
            ask::Askable { account, page },
            |page| First {
                goes_on: page.next.is_some(),
                agents: page.items,
            },
            |_, _| {},
        );
        match self.picked_past_the_first_page() {
            None => self.offered.picked = Reread::default(),
            Some(picked) => cx.stand(
                self,
                |view| &mut view.offered.picked,
                ask::AskableOf {
                    account,
                    agents: vec![picked],
                },
                move |page| (picked, page.items.into_iter().next()),
                |_, _| {},
            ),
        }
        match self.offered.typed().filter(|_| self.picking.is_some()) {
            Some(typed) => cx.stand(
                self,
                |view| &mut view.offered.found,
                ask::AskableNamed {
                    account,
                    starts: typed.clone(),
                    page: first_page(),
                },
                move |page| (typed.clone(), page.items),
                |_, _| {},
            ),
            None if self.awaits_the_picked() => {}
            None => self.offered.found = Reread::default(),
        }
    }
}
