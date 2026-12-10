//! Who can start an agent's conversations, as ownership says (through `policy_view::item`), and
//! what the reader may do by it. An item with no record keeps the rule it had before policies
//! (J-011 Q8).
use ownership::Party;
use policy_view::{Editing, Item, item};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;

const CONVERSATIONS: &str = "agent-conversations-policy";
const STARTS: &str = "Who can start its conversations";
pub(crate) const CLAIM: &str = "Claim who starts them";
pub(crate) const CLAIM_HINT: &str = "Your policies decide it from then on.";

pub(crate) fn conversations_policy(view: &mut Agents) -> &mut Editing<Agents> {
    &mut view.conversations_policy
}

impl Agents {
    pub(crate) fn reader(&self) -> Option<Party> {
        self.me.map(Party::Account)
    }

    fn conversations_item(&self, agent: u64) -> Item {
        Item {
            program: harness::PROGRAM.to_owned(),
            key: harness::tables::CONVERSATIONS.key(&agent),
            label: format!("{}'s conversations", self.agent_name(agent)),
        }
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        match self.screen.agent() {
            Some(agent) => {
                let held = self.conversations_item(agent);
                item::hold(self, conversations_policy, held, reader, cx)
            }
            None => item::let_go(self, conversations_policy),
        }
    }

    pub(crate) fn may_start(&self, agent: u64, before: bool) -> bool {
        let read = self
            .conversations_policy
            .admits(&self.conversations_item(agent));
        match read {
            Some(admits) => self.me.is_some() && admits,
            None => before,
        }
    }

    pub(crate) fn claims(&self, agent: u64, manager: u64) -> bool {
        let editing = &self.conversations_policy;
        let key = self.conversations_item(agent).key;
        let held = editing.item.as_ref().is_some_and(|held| held.key == key);
        let none = editing
            .standing
            .ready()
            .is_some_and(|standing| standing.record.is_none());
        self.me == Some(manager) && held && none
    }

    pub(crate) fn policy_sheet_open(&self) -> bool {
        self.conversations_policy.sheet.is_some()
    }

    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        item::close_sheet(self, conversations_policy, cx);
    }

    pub(crate) fn ownership_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        item::moved(self, conversations_policy, change.as_ref(), cx);
        let touched = |program: &str, key: Vec<u8>| {
            let query = ownership::Query::Effective {
                program: program.to_owned(),
                key,
            };
            change
                .as_ref()
                .is_none_or(|change| change.touches::<ownership::Ownership, _>(&query))
        };
        let conversations = self
            .screen
            .agent()
            .is_some_and(|agent| touched(harness::PROGRAM, self.conversations_item(agent).key));
        let config = self
            .detail
            .ready()
            .and_then(|detail| detail.config_writers.as_ref())
            .is_some_and(|writers| match writers {
                access_contract::Writers::Listed { at, .. } => {
                    touched(files::PROGRAM, files::guard_key(at))
                }
                _ => false,
            });
        if conversations || config {
            self.read_screen(cx);
        }
    }
}

pub(crate) fn conversations_row(
    view: &Agents,
    cx: &mut Context<Agents>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let editing = &view.conversations_policy;
    item::row_titled(
        editing,
        CONVERSATIONS,
        STARTS,
        conversations_policy,
        cx,
        ladder,
        theme,
    )
}

pub(crate) fn sheet(
    view: &Agents,
    cx: &mut Context<Agents>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    item::sheet(
        &view.conversations_policy,
        CONVERSATIONS,
        view.chain.as_str(),
        conversations_policy,
        cx,
        ladder,
        theme,
    )
}
