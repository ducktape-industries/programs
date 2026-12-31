//! An encrypted direct conversation of one person and one agent: who answers there, what the agent keeps of
//! it, and why it gave the newest message there no answer.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::AccountNumber;

/// Why the newest message there has no answer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum NotAnswered {
    /// What failed: asked again, the agent answers it.
    Failed(String) = 0,
    /// The model refused it for good: it is asked of it no more, and the next message is answered.
    Refused = 1,
    /// The agent takes no turns now: it is paused, or nobody runs it any more.
    Paused = 2,
    /// Whoever manages the agent has it answer others than this person.
    Unheard = 3,
    /// The agent ended its turn on no words, asked once more too: it hears the next message as ever.
    Silent = 4,
}

/// How an agent stands in one encrypted direct conversation. The words are as they were encrypted.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedTalk {
    pub agent: AccountNumber,
    /// What people call the provider whose model answers.
    pub provider: String,
    /// The computers that may answer, by their keys. Whichever does reads the conversation as it answers,
    /// and keeps none of it.
    pub computers: Vec<Vec<u8>>,
    pub notes: Option<String>,
    pub stopped: Option<NotAnswered>,
}
