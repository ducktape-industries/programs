//! How a chat message reached an agent harness runs: the relation conversations gave it. Only the
//! turn wakes an agent, and conversations alone decides who takes it.
use ::program::Principal;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations::{Block, Mark, MsgRow};
use identity_contract::AccountNumber;
use store::Map;

pub(crate) const FLOORS: Map<(String, u64), Floor> = Map::new("floor/");
pub(crate) const HELD_TAGS: Map<(AccountNumber, String, u64), Vec<HeldTag>> = Map::new("held-tag/");

/// The newest message of a thread harness heard, whom it tagged and whom it was said to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Floor {
    pub seq: u64,
    pub author: Principal,
    pub tagged: Vec<AccountNumber>,
    pub said_to: Vec<AccountNumber>,
}

/// A message that tagged an agent while the agent it tagged first was the one woken.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeldTag {
    pub seq: u64,
    pub author: Principal,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Mention,
    Direct,
    Thread,
    Listen,
    Watch,
    Waited,
    Notice,
    Reaction,
    Agents,
    Turn,
}

impl Heard {
    pub(crate) fn addressed(self) -> bool {
        matches!(self, Heard::Mention | Heard::Direct)
    }

    pub(crate) fn said_to_the_agent(self) -> bool {
        matches!(
            self,
            Heard::Mention | Heard::Direct | Heard::Notice | Heard::Agents
        )
    }
}

pub(crate) fn taken(row: &MsgRow, agent: AccountNumber) -> Heard {
    if row.notice().is_some() {
        return Heard::Notice;
    }
    let spans = conversations::every_block(&row.blocks).flat_map(Block::spans);
    let tags_agent = (spans.flat_map(|span| &span.marks))
        .any(|mark| matches!(mark, Mark::Mention(Principal::Account(tagged)) if *tagged == agent));
    if tags_agent {
        return Heard::Mention;
    }
    let direct = chat::is_direct(&crate::rooms::room(row));
    if direct {
        return Heard::Direct;
    }
    if conversations::attributed::calls_agents(row) {
        return Heard::Agents;
    }
    match row.thread {
        Some(_) => Heard::Thread,
        None => Heard::Turn,
    }
}

pub(crate) fn root(row: &MsgRow) -> u64 {
    row.thread.unwrap_or(row.seq)
}
