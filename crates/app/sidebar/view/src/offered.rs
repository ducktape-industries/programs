//! Who may tidy Desk: the first page of the agents that answer the reader and, where more do, those
//! a typed name finds. They are read as soon as a tidy is asked for, so who tidies is listed in the
//! picture that asks it and the list is as tall at once as it stays.
use agents_trait::{AskableAgent, PageRequest, Whom, ask};
use view::prelude::*;

use crate::Sidebar;
use crate::asking::Ask;

#[derive(Default)]
pub(crate) struct Offered {
    first: Reread<First>,
    found: Reread<Found>,
}

#[derive(PartialEq)]
struct First {
    agents: Vec<AskableAgent>,
    goes_on: bool,
}

/// The agents a name finds, and that name: one typed since has not been answered yet.
#[derive(PartialEq)]
struct Found {
    starts: String,
    agents: Vec<AskableAgent>,
}

/// What the choice of who tidies lists.
pub(crate) enum Listed<'a> {
    Reading,
    Refused(&'a Error),
    Agents(&'a [AskableAgent]),
}

impl Sidebar {
    /// Whether more agents answer the reader than the first page lists, so a name is typed for them.
    pub(crate) fn finds_tidiers(&self) -> bool {
        let first = self.tidy.offered.first.ready();
        first.is_some_and(|first| first.goes_on)
    }

    pub(crate) fn named_tidier(&self) -> Option<String> {
        let typed = self.over.asking().and_then(Ask::named)?;
        (self.finds_tidiers() & !typed.is_empty()).then_some(typed)
    }

    pub(crate) fn listed_tidiers(&self) -> Listed<'_> {
        let Offered { first, found } = &self.tidy.offered;
        let (agents, refused) = match self.named_tidier() {
            Some(starts) => {
                let found_by_it = found.ready().filter(|found| found.starts == starts);
                (
                    found_by_it.map(|found| &found.agents),
                    found.refused().or(found.failed()),
                )
            }
            None => (first.ready().map(|first| &first.agents), first.failed()),
        };
        match (agents, refused) {
            (Some(agents), _) => Listed::Agents(agents),
            (None, Some(refused)) => Listed::Refused(refused),
            (None, None) if self.whose.account().is_none() => Listed::Agents(&[]),
            (None, None) => Listed::Reading,
        }
    }

    pub(crate) fn tidiers(&self) -> &[AskableAgent] {
        match self.listed_tidiers() {
            Listed::Agents(agents) => agents,
            Listed::Reading | Listed::Refused(_) => &[],
        }
    }

    pub(crate) fn follow_tidiers(&mut self, cx: &mut Context<Self>) {
        let tidies = self.asks_for_a_tidy();
        let asks_who = |ask: &Ask| ask.picks_who() | tidies;
        let is_asked = self.over.asking().is_some_and(asks_who);
        let Some(account) = self.reader.account.filter(|_| is_asked) else {
            self.tidy.offered.first.rest();
            self.tidy.offered.found = Reread::default();
            return;
        };
        let first_page = || PageRequest {
            after: None,
            limit: None,
        };
        let page = first_page();
        cx.stand(
            self,
            |view| &mut view.tidy.offered.first,
            ask::Askable {
                account,
                of: Whom::Anyone,
                page,
            },
            |page| First {
                goes_on: page.next.is_some(),
                agents: page.items,
            },
            |_, _| {},
        );
        let Some(starts) = self.named_tidier() else {
            self.tidy.offered.found = Reread::default();
            return;
        };
        let (page, name) = (first_page(), starts.clone());
        cx.stand(
            self,
            |view| &mut view.tidy.offered.found,
            ask::Askable {
                account,
                of: Whom::Named(starts),
                page,
            },
            move |page| Found {
                starts: name.clone(),
                agents: page.items,
            },
            |_, _| {},
        );
    }

    pub(crate) fn read_tidiers_again(&mut self, cx: &mut Context<Self>) {
        self.tidy.offered = Offered::default();
        cx.notify();
    }
}
