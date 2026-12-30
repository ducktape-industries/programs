//! Whom one program on a computer of the reader's answers, being changed: everyone in the network, or the
//! accounts ticked, of whom any other is found by name.
use view::TextField;
use view::accounts::Found;
use view::prelude::*;

use crate::computers::{Asked, Named};
use crate::hosting::{Answers, Does};
use crate::{Nodes, Pick};

pub(crate) const PICK: &str = "nodes-let-in";

/// What is ticked. The names stand while everyone is, and hold again once everyone is not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Whom {
    pub(crate) is_everyone: bool,
    pub(crate) named: Vec<u64>,
}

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

impl Nodes {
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

    /// Whom `does` is to answer on the computer `key` is of, asked on that computer's page.
    pub(crate) fn ask_who(&mut self, key: &[u8], does: &Does, cx: &mut Context<Self>) {
        let Some(slot) = does.slot() else {
            return;
        };
        if let Pick::Running(_) = self.pick {
            self.choose(Pick::Computer(key.to_vec()), cx);
        }
        self.owned.refused = None;
        self.owned.people = Found::who_answer();
        self.owned.asked = Some(Asked::Who {
            program: does.program.clone(),
            then: Whom {
                is_everyone: slot.listed == Answers::Everyone,
                named: slot.listed.others().to_vec(),
            },
        });
        cx.notify();
    }

    pub(crate) fn tick(&mut self, account: u64, cx: &mut Context<Self>) {
        self.changes(|then| toggled(&mut then.named, account), cx);
    }

    pub(crate) fn tick_everyone(&mut self, cx: &mut Context<Self>) {
        self.owned.picking = None;
        self.changes(|then| then.is_everyone = !then.is_everyone, cx);
    }

    /// The reader's own agents, whoever the program answers now and whoever was picked since.
    pub(crate) fn may_be_named(&self, does: &Does) -> Vec<Named> {
        let mine = self.owned().map(|read| read.agents.as_slice());
        let mine = mine.unwrap_or_default().iter().map(|agent| agent.account);
        let now = does.slot().map(|slot| slot.listed.others());
        let then = self.whom_then().map(|then| then.named.as_slice());
        let others = now.into_iter().chain(then).flatten().copied();
        let named = each_once(mine.chain(others)).into_iter();
        let named = named.map(|account| Named {
            name: self.account_name(account),
            account,
        });
        named.collect()
    }

    pub(crate) fn save_who(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some(Asked::Who { program, then }) = self.owned.asked.clone() else {
            return;
        };
        let on = self.does_on(&key, &program);
        let on = on.filter(|(_, does, _)| does.is_on());
        let Some(((_, does, says), owner)) = on.zip(self.reader.account) else {
            self.owned.leaves_the_question();
            return cx.notify();
        };
        let then = match then.is_everyone {
            true => Answers::Everyone,
            false => Answers::Named {
                its_owner: true,
                others: then.named,
            },
        };
        let node = key.clone();
        let answers = move |host| crate::hosting::answer(host, owner, node, does, then, says);
        self.sends(key, None, answers, cx);
    }

    pub(crate) fn toggle_whom_picker(&mut self, cx: &mut Context<Self>) {
        self.owned.picking = match self.owned.picking {
            Some(_) => None,
            None => Some(Picking::default()),
        };
        cx.notify();
    }

    pub(crate) fn place_whom_picker(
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
        window.focus(design::picker_search(PICK));
        cx.notify();
    }

    pub(crate) fn move_in_whom_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(open) = &mut self.owned.picking {
            open.active = index;
        }
        cx.notify();
    }

    pub(crate) fn enter_whom_picker(&mut self, cx: &mut Context<Self>) {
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
            self.lets_in(account, cx);
        }
    }

    pub(crate) fn lets_in(&mut self, account: u64, cx: &mut Context<Self>) {
        self.owned.picking = None;
        self.changes(
            |then| {
                if !then.named.contains(&account) {
                    then.named.push(account);
                }
            },
            cx,
        );
    }

    pub(crate) fn may_be_picked(&self) -> Vec<u64> {
        let found = self.owned.people.faces().iter().map(|face| face.number);
        let then = self.whom_then().map(|then| then.named.as_slice());
        let ticked = then.unwrap_or_default();
        found.filter(|account| !ticked.contains(account)).collect()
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
        window.focus(design::picker_search(PICK));
        Found::show_more(
            self,
            cx,
            |view| &mut view.owned.people,
            |view| &mut view.accounts,
        );
    }
}
