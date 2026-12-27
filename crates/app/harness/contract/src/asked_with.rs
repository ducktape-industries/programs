//! What an answer of a conversation was asked with, as harness keeps it for good.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// A stretch of the JSON text the request opened with, up to where its messages begin: the system
/// prompt, the tools and what was asked of the model. `since` is the conversation's newest frame as
/// it was first asked with these words, so two answers of one `since` were given the same.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskedWith {
    pub since: u64,
    pub size: u64,
    pub text: String,
    pub next: Option<u64>,
}
