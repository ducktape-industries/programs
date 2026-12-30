//! The rows that say who is at work, where, on what, and what they are writing.
use abi::AccountNumber;
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Principal;
use resource_trait::Address;
use store::standings::On;

use crate::ToolKind;

/// An agent `account` may ask.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskableAgent {
    pub agent: AccountNumber,
    pub name: String,
}

abi::words! {
    pub enum ActivityState {
        /// Its model is asked.
        Preparing = 0,
        /// It writes a post.
        Answering = 1,
        /// Tools it called run.
        Tools = 2,
        /// It waits for work one of its calls started.
        Waiting = 3,
        /// Its model is asked again after an ask that failed.
        Retrying = 4,
        /// It stopped on a failure nothing retries.
        Stopped = 5,
        /// It holds what was said here while its turn runs elsewhere.
        Held = 6,
    }
}

/// A conversation at work at a place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mark {
    pub conversation: u64,
    pub agent: AccountNumber,
    /// With the thread it answers in, where that is one.
    pub at: Address,
    pub state: ActivityState,
}

/// What a conversation works on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub conversation: u64,
    pub agent: AccountNumber,
    /// The place it is held for, with its thread; none where it is held for no place.
    pub at: Option<Stood>,
    /// What its agent says it is about.
    pub topic: Option<String>,
    /// The message that last asked it for something.
    pub asked: Option<AskedIn>,
}

/// A place work is done or asked for at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    pub at: Address,
    /// Whether people talk of anything there, so that the place does not say what the work is.
    pub is_a_room: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskedIn {
    pub place: Stood,
    pub seq: u64,
    pub by: Principal,
}

/// How an open conversation stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standing {
    pub conversation: u64,
    pub agent: AccountNumber,
    pub is_at_work: bool,
    /// When it last moved, in ms; none before anything was said in it.
    pub moved: Option<u64>,
    /// What it rests until, where that is known.
    pub waits_on: Option<On>,
    /// The model that answers in it, where it keeps to one.
    pub model: Option<String>,
}

/// What a conversation's turn has come to: how many tools it called, and what the last does.
/// `is_on_its_way`: the agent works on a computer of its own, which has not taken the turn yet, and
/// `computer` is what that one is called, where no other may take it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TurnNow {
    pub conversation: u64,
    pub tools: u64,
    pub latest: String,
    pub kind: Option<ToolKind>,
    pub icon: Later<Option<String>>,
    pub is_on_its_way: Later<bool>,
    pub computer: Later<Option<String>>,
}

/// A conversation whose ask of its model no account of that provider answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProviderWait {
    pub conversation: u64,
    pub provider: String,
}

/// How much a reader holds of the post a conversation is writing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DraftHeld {
    pub conversation: u64,
    pub message: Option<String>,
    pub bytes: u64,
}

/// The post a conversation is writing: its text from byte `from` on, and the message it will be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Draft {
    pub conversation: u64,
    pub at: Address,
    pub message: String,
    pub from: u64,
    pub text: String,
    /// Whether other words of its agent, under a message of their own, may yet take its place there.
    pub may_give_way: bool,
}

/// What a post of an agent's came from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Origin {
    pub message: String,
    pub conversation: u64,
    /// The place the conversation is held for.
    pub at: Option<Stood>,
    /// Whether it is the one that takes what is said to its agent anywhere else.
    pub is_inbox: bool,
    pub topic: Option<String>,
    pub made: Option<Made>,
}

/// The model's answer a post was written in, its tokens counted.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub model: String,
    /// How hard it was told to think, in a word.
    pub effort: Option<String>,
    pub read: u64,
    /// How many of those it read again at less.
    pub cached: u64,
    pub wrote: u64,
    /// How much of what the model takes at once was filled, in percent.
    pub filled: Option<u64>,
}
