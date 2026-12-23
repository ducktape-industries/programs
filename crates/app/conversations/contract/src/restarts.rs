//! One start of a sealed conversation's group anew, as `Restarts` answers it: the generation begun
//! and the seq of the newest message before it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Restart {
    pub generation: u64,
    pub newest: u64,
}
