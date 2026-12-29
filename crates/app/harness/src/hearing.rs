//! How a message reached an agent harness runs, as the agent reads it: tagged, said to it directly,
//! a notice, a person's call to the room's agents, or a person's untagged word that gave it the
//! turn (turn.rs decides who takes the turn; this names how).
use ::program::Principal;
use identity_contract::AccountNumber;
use messaging_trait::message::{RoomMention, every_block, room_mentions};
use messaging_trait::{Block, Mark, Message};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Heard {
    Mention,
    Direct,
    Thread,
    Notice,
    Agents,
    Turn,
}

pub(crate) fn taken(said: &Message, agent: AccountNumber, by_a_person: bool) -> Heard {
    if said.notice().is_some() {
        return Heard::Notice;
    }
    if tags(said, agent) {
        return Heard::Mention;
    }
    let direct = chat_contract::is_direct(&crate::rooms::room(said));
    if direct {
        return Heard::Direct;
    }
    let calls_agents = room_mentions(&said.blocks).any(RoomMention::calls_agents);
    if by_a_person && calls_agents {
        return Heard::Agents;
    }
    match said.thread() {
        Some(_) => Heard::Thread,
        None => Heard::Turn,
    }
}

pub(crate) fn tags(said: &Message, agent: AccountNumber) -> bool {
    let spans = every_block(&said.blocks).flat_map(Block::spans);
    (spans.flat_map(|span| &span.marks))
        .any(|mark| matches!(mark, Mark::Mention(Principal::Account(tagged)) if *tagged == agent))
}

pub(crate) fn root(said: &Message) -> u64 {
    said.thread().unwrap_or(said.seq)
}
