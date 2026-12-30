//! What only the program's own questions say of a key.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// A key's recorded agreement to remove a senior key of its account.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RemovalAgreement {
    pub removed: Vec<u8>,
    pub agreeing: Vec<u8>,
}

/// Whether a key acts for an account, and if it did, the height it stopped at: `Until` a height
/// means it still acted at every block before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Acting {
    Now,
    Until(u64),
    Never,
}
