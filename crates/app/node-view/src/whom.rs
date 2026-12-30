//! Whom one program on a computer answers, being changed: every agent of the owner's or the ones
//! chosen, and the accounts the owner lends all their computers to, found by name.
use hosting_view::{Answers, Does, Stands, Whom};
use view::TextField;
use view::accounts::Found;
use view::prelude::*;

use crate::Nodes;
use crate::computers::{Asked, Named};

pub(crate) const LEND: &str = "nodes-lend";

/// The list open over the picker, and what is typed in its search.
#[derive(Default)]
pub(crate) struct Picking {
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
    pub(crate) search: TextField,
    pub(crate) scroll: UniformListScrollHandle,
}

impl Picking {
    pub(crate) fn typed(&self) -> String {
        self.search.text().trim().to_owned()
    }
}

fn toggled(each: &mut Vec<u64>, account: u64) {
    match each.iter().position(|one| *one == account) {
        Some(at) => drop(each.remove(at)),
        None => each.push(account),
    }
}

fn each_once(accounts: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut each = Vec::new();
    for account in accounts {
        if !each.contains(&account) {
            each.push(account);
        }
    }
    each
}

pub(crate) fn named_in(answers: &Answers) -> &[u64] {
    match answers {
        Answers::Anyone => &[],
        Answers::ItsOwners { beside: each } | Answers::Named(each) => each,
    }
}

impl Nodes {
    fn whom_now(&self, does: &Does) -> Option<Whom> {
        let Stands::On { answers, .. } = &does.stands else {
            return None;
        };
        Some(Whom {
            answers: answers.clone(),
            lent: self.owned()?.computers.lent.clone(),
        })
    }

    pub(crate) fn whom_then(&self) -> Option<&Whom> {
        match self.owned.asked.as_ref()? {
            Asked::Who { then, .. } => Some(then),
            Asked::Limits(_) | Asked::Remove => None,
        }
    }

    fn changes(&mut self, change: impl FnOnce(&mut Whom), cx: &mut Context<Self>) {
        if let Some(Asked::Who { then, .. }) = &mut self.owned.asked {
            change(then);
        }
        cx.notify();
    }

    pub(crate) fn ask_who(&mut self, does: &Does, cx: &mut Context<Self>) {
        let Some(mut then) = self.whom_now(does) else {
            return;
        };
        if then.answers == Answers::Anyone {
            then.answers = Answers::ItsOwners { beside: Vec::new() };
        }
        self.owned.refused = None;
        self.owned.people = Found::who_answer();
        self.owned.asked = Some(Asked::Who {
            program: does.program.clone(),
            then,
        });
        cx.notify();
    }

    pub(crate) fn tick(&mut self, account: u64, cx: &mut Context<Self>) {
        let ticks = |then: &mut Whom| match &mut then.answers {
            Answers::ItsOwners { beside: each } | Answers::Named(each) => toggled(each, account),
            Answers::Anyone => {}
        };
        self.changes(ticks, cx);
    }

    pub(crate) fn tick_lent(&mut self, account: u64, cx: &mut Context<Self>) {
        self.changes(|then| toggled(&mut then.lent, account), cx);
    }

    fn its_owners(&self) -> Vec<u64> {
        let Some(read) = self.owned() else {
            return Vec::new();
        };
        let agents = read.agents.iter().map(|agent| agent.account);
        each_once(agents.chain(read.computers.lent.iter().copied()))
    }

    pub(crate) fn tick_all_mine(&mut self, cx: &mut Context<Self>) {
        let mine = self.its_owners();
        self.changes(
            |then| {
                then.answers = match std::mem::replace(&mut then.answers, Answers::Anyone) {
                    Answers::ItsOwners { beside } => {
                        Answers::Named(each_once(mine.into_iter().chain(beside)))
                    }
                    Answers::Named(mut each) => {
                        each.retain(|account| !mine.contains(account));
                        Answers::ItsOwners { beside: each }
                    }
                    Answers::Anyone => Answers::Anyone,
                }
            },
            cx,
        );
    }

    fn named(&self, accounts: Vec<u64>) -> Vec<Named> {
        let named = accounts.into_iter().map(|account| Named {
            name: self.account_name(account),
            account,
        });
        named.collect()
    }

    pub(crate) fn may_be_named(&self, does: &Does) -> Vec<Named> {
        let then = self.whom_then().map(|then| &then.answers);
        let mine = match then {
            Some(Answers::Named(_)) => self.its_owners(),
            Some(Answers::ItsOwners { .. } | Answers::Anyone) | None => Vec::new(),
        };
        let now = self.whom_now(does).map(|now| now.answers);
        let now = now.iter().flat_map(named_in);
        let then = then.into_iter().flat_map(named_in);
        self.named(each_once(mine.into_iter().chain(now.chain(then).copied())))
    }

    pub(crate) fn may_be_lent_to(&self) -> Vec<Named> {
        let now = self.owned().map(|read| read.computers.lent.as_slice());
        let then = self.whom_then().map(|then| then.lent.as_slice());
        let each = now.into_iter().chain(then).flatten().copied();
        self.named(each_once(each))
    }

    pub(crate) fn save_who(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some(Asked::Who { program, then }) = self.owned.asked.clone() else {
            return;
        };
        let read = self.owned();
        let does = read.and_then(|read| read.computers.of(&key)?.does(&program));
        let now = does.and_then(|does| match &does.stands {
            Stands::On { slot, .. } => Some((*slot, self.whom_now(does)?)),
            _ => None,
        });
        let Some((slot, now)) = now else {
            self.owned.leaves_the_question();
            return cx.notify();
        };
        let owner = self.storages.reader.unwrap_or_default();
        let at = (owner, key.clone(), program);
        let answers = move |host| hosting_view::answer(host, at, slot, now, then);
        self.sends(key, None, answers, cx);
    }

    pub(crate) fn toggle_lending(&mut self, cx: &mut Context<Self>) {
        self.owned.picking = match self.owned.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    pub(crate) fn place_lending(
        &mut self,
        over: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unplaced = self.owned.picking.as_mut();
        let Some(open) = unplaced.filter(|open| open.over.is_none()) else {
            return;
        };
        open.over = Some(over);
        window.focus(design::picker_search(LEND));
        cx.notify();
    }

    pub(crate) fn move_in_lending(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.owned.picking {
            open.active = index;
        }
        cx.notify();
    }

    pub(crate) fn enter_lending(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.owned.picking else {
            return;
        };
        let (on, typed) = (open.active, open.typed());
        let is_told = !typed.is_empty() && self.owned.people.is_of(&typed);
        let picks_somebody_unseen = on == 0 && !is_told;
        if picks_somebody_unseen {
            return;
        }
        if let Some(account) = self.may_be_picked().get(on).copied() {
            self.lends_to(account, cx);
        }
    }

    pub(crate) fn lends_to(&mut self, account: u64, cx: &mut Context<Self>) {
        self.owned.picking = None;
        self.changes(
            |then| {
                if !then.lent.contains(&account) {
                    then.lent.push(account);
                }
            },
            cx,
        );
    }

    pub(crate) fn may_be_picked(&self) -> Vec<u64> {
        let found = self.owned.people.faces().iter().map(|face| face.number);
        let others = found.filter(|account| Some(*account) != self.storages.reader);
        let lent = self.whom_then().map(|then| then.lent.as_slice());
        let lent = lent.unwrap_or_default();
        others.filter(|account| !lent.contains(account)).collect()
    }

    pub(crate) fn look_for_whom(&mut self, cx: &mut Context<Self>) {
        let Some(open) = &self.owned.picking else {
            self.owned.people.close();
            return;
        };
        let typed = open.typed();
        Found::look(
            self,
            &typed,
            cx,
            |view| &mut view.owned.people,
            |view| &mut view.accounts,
        );
    }

    pub(crate) fn look_for_whom_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(design::picker_search(LEND));
        Found::show_more(
            self,
            cx,
            |view| &mut view.owned.people,
            |view| &mut view.accounts,
        );
    }
}
