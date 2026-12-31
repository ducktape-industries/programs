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
    /// Another conversation of the agent wrote it, to be said there by the one that talks there.
    ToSay {
        conversation: u64,
        opened_for: Option<crate::Place>,
    },
}

/// The message that last asked a conversation's agent for something: who wrote it, where it stands and
/// the thread it is in, whose words are read there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskedIn {
    pub by: Principal,
    pub at: ::resource_trait::Address,
    pub seq: u64,
    pub thread: Option<u64>,
}

impl AskedIn {
    pub fn of(heard: &Envelope) -> Option<AskedIn> {
        let at = heard.place.post.clone().filter(|_| heard.why.asks())?;
        Some(AskedIn {
            by: heard.author.clone(),
            at,
            seq: heard.seq?,
            thread: heard.thread,
        })
    }
}

impl HeardWhy {
    /// Whether it asks the agent for something, as a notice, a reaction, what a wait was for and its own words do
    /// not.
    pub fn asks(&self) -> bool {
        match self {
            HeardWhy::Mention
            | HeardWhy::Direct
            | HeardWhy::Thread
            | HeardWhy::Listen
            | HeardWhy::Agents
            | HeardWhy::Turn => true,
            HeardWhy::Watch
            | HeardWhy::Waited
            | HeardWhy::Notice
            | HeardWhy::Reaction { .. }
            | HeardWhy::ToSay { .. } => false,
        }
    }
}

/// A place, named by its program's own label.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spot {
    pub resource: ::resource_trait::Resource,
    pub post: Option<::resource_trait::Address>,
    pub label: Option<::resource_trait::Label>,
}

/// The message a notice names, or words of the agent's own that a message answers and that none of its
/// conversations wrote.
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
