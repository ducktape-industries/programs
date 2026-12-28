//! Why no account of a provider answers a call now, and what ends that.
use super::*;

/// With no limit and nothing out of use, the network has no account of the provider.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standstill {
    pub provider: String,
    /// What a person calls the provider, like Anthropic.
    pub provider_name: String,
    /// There where some account works and each that does has reached its limit.
    pub limited: Option<LimitReached>,
    /// The accounts nothing is asked of until somebody acts, in the order model asks them.
    pub out: Vec<OutOfUse>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LimitReached {
    /// When the first of the accounts may be asked again, none where its provider didn't say.
    pub until: Option<u64>,
}

/// An account and why it is out of use: its sign-in lapsed, its key was refused (`State::Lapsed`), or it
/// runs on no node (`State::Failed`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OutOfUse {
    pub account: Account,
    pub label: Option<String>,
}
