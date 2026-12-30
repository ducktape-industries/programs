//! What a command does as the account it runs for, while its call is open: an op it sends comes to
//! whoever asked for the call, who sends it on, and so does a query, which its computer asks without
//! a block. Both are written as an agent writes them, in JSON.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::AccountNumber;

/// How a command reaches whoever asked for its call, in ops and queries of that program's own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AsAgent {
    /// The bytes of an op up to the [`Carried`] it ends with. It answers a [`CarriedAnswer`].
    pub sends: Vec<u8>,
    /// The bytes of a query up to the [`CarriedQuery`] it ends with, asked by the computer the
    /// command is on and signed with that computer's key. It answers a [`CarriedAnswer`].
    pub reads: Vec<u8>,
}

/// `ask` is the command's own word for what it sends: the same one heard again is the same request.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carried {
    pub call: u64,
    pub agent: AccountNumber,
    pub program: String,
    pub request: CarriedRequest,
    pub ask: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CarriedRequest {
    Op(String),
    Query(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CarriedAnswer {
    Answered(String),
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CarriedQuery {
    pub call: u64,
    pub program: String,
    pub query: String,
}
