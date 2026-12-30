//! What an agent's tool that reads a conversation sends, for the program that hosts it: the resource
//! as its tool file spells it, and the tool's other arguments as text.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Resource;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum ToolQuery {
    Messages(MessagesArgs),
    Thread(ThreadArgs),
    Search(SearchArgs),
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct MessagesArgs {
    pub resource: Resource,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct ThreadArgs {
    pub resource: Resource,
    pub root: u64,
    pub cursor: Option<String>,
}

/// Every place is searched, or, with `id`, that resource of `program`'s `kind` alone. A hit names a
/// resource of that kind by its id and any other place whole, under the key `called`.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct SearchArgs {
    pub text: String,
    pub program: String,
    pub kind: String,
    pub id: Option<String>,
    pub called: String,
    /// This many bytes on each side of each match, in place of the sentences that hold one.
    pub around: Option<u64>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}
