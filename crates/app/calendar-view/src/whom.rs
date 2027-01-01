//! Whose days are shown. Everybody's are until somebody is left out, so whoever opens a network's
//! calendar for the first time sees what goes on there. Whom and which lists a reader turned off
//! stays on their device, since it says something of them and nothing of the calendar; whom they
//! look at alone for a moment isn't kept at all.
use std::collections::BTreeSet;

use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSerialize};
use calendar_contract::{AT_ONCE, List, PageRequest};
use identity_role::{Known, Sort, Which};
use view::host::Error;
use view::prelude::*;

use crate::Calendar;
use crate::held::Thing;

/// How many people, and then how many agents, stand on it before anybody chose.
const PEOPLE: u64 = 60;
const AGENTS: u64 = AT_ONCE as u64 - PEOPLE;

/// What a reader chose of the calendar for good, on their device.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Whom {
    /// Those whose days aren't shown.
    off: BTreeSet<AccountNumber>,
    /// Those who were looked for and put on it, on a network with more accounts than stand here at
    /// once.
    added: BTreeSet<AccountNumber>,
    /// The lists that everybody has and this reader turned off, by their addresses.
    lists_off: BTreeSet<String>,
}

/// Whom the days are narrowed to for now, by a press on somebody over them; nobody means everybody.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Only {
    of: BTreeSet<AccountNumber>,
    /// Those who were in something while these days were shown, so that a name isn't gone from over
    /// them once only another's are.
    seen: BTreeSet<AccountNumber>,
}

impl Only {
    pub(crate) fn is_on(&self, account: AccountNumber) -> bool {
        self.of.is_empty() | self.of.contains(&account)
    }

    pub(crate) fn is_everybody(&self) -> bool {
        self.of.is_empty()
    }

    /// The first one pressed is shown alone, another beside it, and once more each goes again.
    pub(crate) fn presses(&mut self, account: AccountNumber) {
        let was_there = self.of.remove(&account);
        if !was_there {
            self.of.insert(account);
        }
    }

    /// Shows the days of one of them alone, or everybody's.
    pub(crate) fn narrows_to(&mut self, account: Option<AccountNumber>) {
        self.of = account.into_iter().collect();
    }

    pub(crate) fn is_alone(&self, account: AccountNumber) -> bool {
        (self.of.len() == 1) & self.of.contains(&account)
    }

    pub(crate) fn sees(&mut self, items: &[Thing]) {
        for item in items {
            match item {
                Thing::Event(shown) => {
                    let there = shown.people.iter().filter_map(|there| there.read());
                    self.seen.extend(there.map(|there| there.account));
                }
                Thing::Listed(listed) => self.seen.extend(&listed.whose),
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Everybody {
    people: Reread<Vec<Known>>,
    agents: Reread<Vec<Known>>,
}

impl Everybody {
    pub(crate) fn is_known(&self) -> bool {
        let is_known = |some: &Reread<Vec<Known>>| some.ready().is_some() | some.failed().is_some();
        is_known(&self.people) & is_known(&self.agents)
    }

    pub(crate) fn is_agent(&self, account: AccountNumber) -> bool {
        self.agents
            .ready()
            .is_some_and(|agents| agents.iter().any(|agent| agent.number == account))
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = AccountNumber> {
        let both = [&self.people, &self.agents].into_iter();
        both.flat_map(|some| some.ready().into_iter().flatten())
            .map(|known| known.number)
    }

    pub(crate) fn refused(&self) -> Option<&Error> {
        self.people.failed().or(self.agents.failed())
    }
}

impl Whom {
    pub(crate) fn is_on(&self, account: AccountNumber) -> bool {
        !self.off.contains(&account)
    }

    pub(crate) fn turns(&mut self, account: AccountNumber) {
        let was_off = self.off.remove(&account);
        if !was_off {
            self.off.insert(account);
        }
    }

    pub(crate) fn adds(&mut self, account: AccountNumber) {
        self.off.remove(&account);
        self.added.insert(account);
    }

    pub(crate) fn is_list_on(&self, list: &List) -> bool {
        let is_everybodys = list.shown.is_some() | (list.is_somebodys & list.hidden.is_none());
        is_everybodys & !self.lists_off.contains(&list.address)
    }

    pub(crate) fn turns_list(&mut self, address: &str) {
        let was_off = self.lists_off.remove(address);
        if !was_off {
            self.lists_off.insert(address.to_owned());
        }
    }

    pub(crate) fn turns_list_on(&mut self, address: &str) {
        self.lists_off.remove(address);
    }

    /// Whose days are asked for: whom they are narrowed to, else the reader, whoever was put on it
    /// by hand and then the others, for as many as one question takes.
    pub(crate) fn asked(
        &self,
        only: &Only,
        everybody: &Everybody,
        reader: Option<AccountNumber>,
    ) -> Vec<AccountNumber> {
        let mut asked: Vec<AccountNumber> = only.of.iter().copied().collect();
        if only.is_everybody() {
            let first = reader.into_iter().chain(self.added.iter().copied());
            for account in first.chain(everybody.all()) {
                if self.is_on(account) & !asked.contains(&account) {
                    asked.push(account);
                }
            }
        }
        asked.truncate(AT_ONCE);
        asked.sort_unstable();
        asked
    }

    /// Who stands over the days: the reader, then people, then agents, of those who are in
    /// something there and those who were put there by hand.
    pub(crate) fn stand(
        &self,
        only: &Only,
        everybody: &Everybody,
        reader: Option<AccountNumber>,
    ) -> Vec<AccountNumber> {
        let usual = only.seen.iter().chain(&self.added).copied();
        let usual = usual.filter(|one| self.is_on(*one));
        let all: BTreeSet<AccountNumber> = usual.chain(only.of.iter().copied()).collect();
        let mut all: Vec<AccountNumber> = all.into_iter().collect();
        all.sort_by_key(|account| {
            let is_the_reader = Some(*account) == reader;
            (!is_the_reader, everybody.is_agent(*account), *account)
        });
        all
    }
}

impl Calendar {
    pub(crate) fn narrows_to(&mut self, account: Option<AccountNumber>, cx: &mut Context<Self>) {
        self.only.narrows_to(account);
        self.read_days(cx);
        cx.notify();
    }

    pub(crate) fn presses_person(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        self.only.presses(account);
        self.read_days(cx);
        cx.notify();
    }

    pub(crate) fn read_everybody(&mut self, cx: &mut Context<Self>) {
        self.read_some(Sort::Person, PEOPLE, |all| &mut all.people, cx);
        self.read_some(Sort::Agent, AGENTS, |all| &mut all.agents, cx);
    }

    fn read_some(
        &mut self,
        sort: Sort,
        limit: u64,
        at: fn(&mut Everybody) -> &mut Reread<Vec<Known>>,
        cx: &mut Context<Self>,
    ) {
        let question = identity_role::ask::Find {
            which: Which::Of(sort),
            page: PageRequest::first(limit),
        };
        cx.stand(
            self,
            move |view| at(&mut view.everybody),
            question,
            |found| {
                found
                    .accounts
                    .items
                    .iter()
                    .filter_map(|known| known.read())
                    .collect()
            },
            move |view, cx| {
                let known = at(&mut view.everybody).ready().into_iter().flatten();
                view.accounts.meet(known.cloned());
                view.read_days(cx);
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINA: AccountNumber = 15;
    const JUN: AccountNumber = 18;

    #[test]
    fn whoever_is_turned_off_can_be_turned_on_again() {
        let mut whom = Whom::default();
        let (only, everybody) = (Only::default(), Everybody::default());
        whom.adds(JUN);
        assert_eq!(whom.asked(&only, &everybody, Some(MINA)), [MINA, JUN]);
        whom.turns(JUN);
        assert_eq!(whom.asked(&only, &everybody, Some(MINA)), [MINA]);
        assert!(whom.stand(&only, &everybody, Some(MINA)).is_empty());
        whom.turns(JUN);
        assert_eq!(whom.asked(&only, &everybody, Some(MINA)), [MINA, JUN]);
    }

    #[test]
    fn a_press_shows_one_alone_and_the_names_of_the_others_stay_to_be_pressed() {
        let whom = Whom::default();
        let everybody = Everybody::default();
        let mut only = Only {
            seen: [MINA, JUN].into(),
            ..Only::default()
        };
        only.presses(JUN);
        assert!(only.is_on(JUN) && !only.is_on(MINA));
        assert_eq!(whom.asked(&only, &everybody, Some(MINA)), [JUN]);
        assert_eq!(whom.stand(&only, &everybody, Some(MINA)), [MINA, JUN]);
        only.presses(MINA);
        assert!(only.is_on(JUN) && only.is_on(MINA));
        only.presses(MINA);
        only.presses(JUN);
        assert!(only.is_everybody() && only.is_on(MINA));
    }
}
