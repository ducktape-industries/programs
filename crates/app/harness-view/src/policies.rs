//! Who can start an agent's conversations: the policy of the row its manager claimed (through
//! `policy_view::item`), or, until then, harness's own rule. Whether the reader may is harness's
//! to answer (`MayStart`).
use ownership_contract::Party;
use policy_view::{Editing, Item, item};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;

const CONVERSATIONS: &str = "agent-conversations-policy";
const STARTS: &str = "Who can start its conversations";
const UNCLAIMED: &str = "Its manager and the network's owners";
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
            program: harness_contract::PROGRAM.to_owned(),
            key: harness_contract::tables::CONVERSATIONS.key(&agent),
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

    fn unclaimed(&self) -> bool {
        self.conversations_policy
            .standing
            .ready()
            .is_some_and(|standing| standing.record.is_none())
    }

    pub(crate) fn claims(&self, agent: u64, manager: u64) -> bool {
        let editing = &self.conversations_policy;
        let key = self.conversations_item(agent).key;
        let held = editing.item.as_ref().is_some_and(|held| held.key == key);
        self.me == Some(manager) && held && self.unclaimed()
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
            let query = ownership_contract::Query::Effective {
                program: program.to_owned(),
                key,
            };
            change
                .as_ref()
                .is_none_or(|change| change.touches::<ownership_contract::Contract, _>(&query))
        };
        let conversations = self.screen.agent().is_some_and(|agent| {
            touched(
                harness_contract::PROGRAM,
                self.conversations_item(agent).key,
            )
        });
        let config = self
            .detail
            .ready()
            .and_then(|detail| detail.config_writers.as_ref())
            .is_some_and(|writers| match writers {
                access_contract::Writers::Listed { at, .. } => {
                    touched(files_contract::PROGRAM, files_contract::guard_key(at))
                }
                _ => false,
            });
        if conversations || config {
            self.parts.writers = true;
            self.read_parts(cx);
        }
    }
}

pub(crate) fn conversations_row(
    view: &Agents,
    cx: &mut Context<Agents>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    if view.unclaimed() {
        let words = UNCLAIMED.to_owned();
        let row = item::row_saying(CONVERSATIONS, STARTS, words, ladder, theme);
        return Some(row);
    }
    item::row_titled(
        &view.conversations_policy,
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
