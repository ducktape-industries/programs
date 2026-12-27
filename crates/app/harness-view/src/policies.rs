//! Who can start an agent's conversations: the policy of the row its manager claimed (through
//! `policy_view::item`), or, until then, harness's own rule. Whether the reader may is harness's
//! to answer (`MayStart`).
use harness_contract::AgentSetup;
use ownership_contract::Party;
use policy_view::{Item, Label, item};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Agents;
use crate::words::runs_here;

const CONVERSATIONS: &str = "agent-conversations-policy";
const STARTS: &str = "Who can start its conversations";
const UNCLAIMED: &str = "Its manager and the network's owners";
pub(crate) const CLAIM: &str = "Claim who starts them";
pub(crate) const CLAIM_HINT: &str = "Your policies decide it from then on.";

impl Agents {
    pub(crate) fn reader(&self) -> Option<Party> {
        self.me.map(Party::Account)
    }

    fn conversations_item(&self, agent: u64) -> Item {
        Item {
            program: harness_contract::PROGRAM.to_owned(),
            key: harness_contract::owned_key(agent),
            label: Label::Name(format!("{}'s conversations", self.agent_name(agent))),
        }
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        match self.screen.agent() {
            Some(agent) => {
                let held = self.conversations_item(agent);
                self.conversations_policy.hold(held, reader, cx)
            }
            None => self.conversations_policy.let_go(cx),
        }
    }

    fn unclaimed(&self, agent: u64) -> bool {
        let held = self.conversations_item(agent);
        let standing = self.conversations_policy.standing(&held);
        standing.is_some_and(|standing| standing.record.is_none())
    }

    pub(crate) fn claims(&self, setup: &AgentSetup) -> bool {
        let is_its_manager = self.me == Some(setup.manager);
        is_its_manager && runs_here(&setup.configured) && self.unclaimed(setup.agent)
    }

    pub(crate) fn policy_sheet_open(&self) -> bool {
        self.conversations_policy.sheet_is_open()
    }

    pub(crate) fn close_policy_sheet(&mut self, cx: &mut Context<Self>) {
        self.conversations_policy.close_sheet(cx);
    }
}

pub(crate) fn conversations_row(
    view: &Agents,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let agent = view.screen.agent()?;
    if view.unclaimed(agent) {
        let words = UNCLAIMED.to_owned();
        let row = item::row_saying(CONVERSATIONS, STARTS, words, ladder, theme);
        return Some(row);
    }
    let policy = &view.conversations_policy;
    policy.row_titled(CONVERSATIONS, STARTS, ladder, theme)
}

pub(crate) fn sheet(view: &Agents, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let policy = &view.conversations_policy;
    policy.sheet(CONVERSATIONS, view.chain.as_str(), ladder, theme)
}
