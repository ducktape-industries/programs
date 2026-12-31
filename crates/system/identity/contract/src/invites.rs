//! What the program's own screen is told of the invites somebody made.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// The longest an invite works, 3 days, and how long one works that says nothing of it.
pub const LONGEST_INVITE_MINUTES: u32 = 3 * 24 * 60;

/// An invite nobody used, and when it ends, in milliseconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnusedInvite {
    pub key: Vec<u8>,
    pub until: u64,
}
