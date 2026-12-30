//! What the sender keeps of what devices say their person saw, and what it keeps back for that.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const WAIT_MS: u64 = 60_000;

/// What one device said its person saw, by its place among what the account's devices said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SeenAt {
    pub account: AccountNumber,
    pub order: u64,
}

/// An account's alerts up to a change, which wait for their person to see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waiting {
    pub account: AccountNumber,
    pub through: u64,
}
