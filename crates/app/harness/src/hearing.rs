//! How a message reached an agent harness runs, as the agent reads it: tagged, said to it directly,
//! a notice, a person's call to the room's agents, or a person's untagged word that gave it the
//! turn (turn.rs decides who takes the turn; this names how).
use ::program::Principal;
use conversations_contract::{Block, Mark, MsgRow};
use identity_contract::AccountNumber;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Mention,
    Direct,
    Thread,
    Notice,
    Agents,
    Turn,
}

pub(crate) fn taken(row: &MsgRow, agent: AccountNumber, by_a_person: bool) -> Heard {
    if row.notice().is_some() {
        return Heard::Notice;
    }
    let spans = conversations_contract::every_block(&row.blocks).flat_map(Block::spans);
    let tags_agent = (spans.flat_map(|span| &span.marks))
        .any(|mark| matches!(mark, Mark::Mention(Principal::Account(tagged)) if *tagged == agent));
    if tags_agent {
        return Heard::Mention;
    }
    let direct = chat_contract::is_direct(&crate::rooms::room(row));
    if direct {
        return Heard::Direct;
    }
    let person_calls_agents = by_a_person && conversations_contract::attributed::calls_agents(row);
    if person_calls_agents {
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
