//! A link another program keeps to a message, as `Linking` answers it: the message, the one its
//! thread opened on, and the duck:// link of the thing that links it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// The messages of a timeline from one seq on, and up to another where one is named.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Between {
    pub from: u64,
    pub before: Option<u64>,
}

impl Between {
    pub fn one(seq: u64) -> Self {
        Self {
            from: seq,
            before: Some(seq.saturating_add(1)),
        }
    }

    pub fn holds(&self, seq: u64) -> bool {
        seq >= self.from && self.before.is_none_or(|before| seq < before)
    }
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Linking {
    pub root: u64,
    pub seq: u64,
    pub link: String,
}
