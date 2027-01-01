//! How a message reached an agent harness runs, as the agent reads it: tagged, said to it directly,
//! a notice, a person's call to the room's agents, or a person's untagged word that gave it the
//! turn (turn.rs decides who takes the turn; this names how).
use ::program::Principal;
use identity_role::AccountNumber;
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
    let direct = rooms_trait::direct::is_direct(&crate::timelines::room(said));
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
    tagged(said).contains(&agent)
}

pub(crate) fn tagged(said: &Message) -> Vec<AccountNumber> {
    let spans = every_block(&said.blocks).flat_map(Block::spans);
    let marks = spans.flat_map(|span| &span.marks);
    let accounts = marks.filter_map(|mark| match mark {
        Mark::Mention(Principal::Account(tagged)) => Some(*tagged),
        _ => None,
    });
    accounts.collect()
}
