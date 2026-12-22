//! What an agent heard, as harness read it when it heard it: who, why, where (as the place's
//! own program names it), which message and thread, and whether the place takes thread replies.
use ::program::Principal;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// One heard input and how it reached the conversation.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeardInput {
    pub envelope: Envelope,
    pub via: Via,
}

/// Who said what, where and why, as heard.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Envelope {
    pub author: Principal,
    pub name: String,
    pub client: Option<String>,
    pub why: HeardWhy,
    pub place: Spot,
    pub seq: Option<u64>,
    pub thread: Option<u64>,
    pub threads: bool,
    pub text: String,
    pub names: Option<Named>,
}

/// HeardWhy the agent heard it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum HeardWhy {
    /// It tags the agent.
    Mention,
    /// It was written to the agent directly.
    Direct,
    /// It answers the agent in a thread.
    Thread,
    /// It was written at the top level of a room the agent listens to.
    Listen,
    /// It was written in a room a message wait watches.
    Watch,
    /// It ended a message wait.
    Waited,
    /// It is a notice to the agent.
    Notice,
    /// Someone reacted to the agent's message with this emoji.
    Reaction { emoji: String },
    /// It calls the room's agents.
    Agents,
    /// The place hands the agent the turn.
    Turn,
}

/// A place, named by its program's own label.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spot {
    pub resource: ::conversations_contract::Resource,
    pub post: Option<::conversations_contract::Address>,
    pub label: Option<::conversations_contract::Label>,
}

/// The message a notice names.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Named {
    pub author: Principal,
    pub name: String,
    pub place: Spot,
    pub seq: u64,
    pub text: String,
}

/// How a heard input reached the conversation.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Via {
    /// Straight from the place it was said in.
    Heard,
    /// It ended this message wait.
    Wait { wait: u64 },
    /// From the notice queue, unanswered, with the conversation that closed before answering it.
    Queue { closed: Option<Closed> },
    /// It gave the agent its turn and is owed an answer where it was said, on line owed: heard
    /// there, with the wait it ended, or from a conversation that closed before answering it.
    Owed {
        owed: u64,
        wait: Option<u64>,
        closed: Option<Closed>,
    },
}

/// A conversation that closed before it answered what it held.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Closed {
    pub thread: u64,
    pub by: String,
    pub height: u64,
}
