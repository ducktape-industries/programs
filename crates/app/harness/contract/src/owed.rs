use ::program::Principal;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::Address;

/// An answer an agent owes: the record's number, where and which message gave it the turn, and who
/// said it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Owed {
    pub id: u64,
    pub at: Address,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
}
