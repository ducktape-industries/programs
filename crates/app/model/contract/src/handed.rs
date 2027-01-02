//! The shape of the op `Hand`, which model refuses, as the query `WaysHanded` lists nothing: a harness
//! built while model still handed work to a provider's own program says that it may send both, and is
//! held back wherever model can't read them.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub prompt: String,
    pub model: String,
    pub code: Option<Code>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Code {
    pub remote: String,
    pub node: Option<String>,
    pub commit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Done {
    pub answer: String,
    pub patch: String,
    pub not_done: Vec<String>,
}
