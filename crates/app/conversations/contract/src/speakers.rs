//! Who has spoken in one thread or at one place, as `Speakers` answers it: the message it opens
//! with, and each account's newest message there.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::PageResponse;

use crate::AccountNumber;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Speakers {
    pub opened: Option<u64>,
    pub speakers: PageResponse<Speaker>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Speaker {
    pub account: Option<AccountNumber>,
    pub seq: u64,
}
