//! An account in one line of plain values, for whoever follows how the accounts do over time.
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// `account` is its provider and its name with a slash between. `used` is how much is used, in millionths,
/// of the window it runs out of first, all of it while its provider refuses it, and `fills` when that window
/// is full again, in Unix milliseconds; both are null where no window is known or the account is not ready.
/// `open_since` is when the answer of it that is open longest was asked for, in Unix milliseconds, and null
/// while none is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountInShort {
    pub account: String,
    pub state: Standing,
    pub used: Option<u64>,
    pub fills: Option<u64>,
    pub answered: u64,
    pub limited: u64,
    pub open_since: Later<Option<u64>>,
}

/// Whether an account can be asked, without why it cannot, which Status says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    /// Its computer has not opened it yet.
    Waiting,
    /// It answers calls.
    Ready,
    /// It answers, and its provider refuses it until a window is full again.
    Full,
    /// Signed out, or its key refused.
    Lapsed,
    /// It never worked, runs on no computer, or no adapter calls its provider.
    Failed,
}
