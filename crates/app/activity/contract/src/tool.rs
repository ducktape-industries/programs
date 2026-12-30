//! What the network_activity tool sends, with its arguments as text, and what it answers.
use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToolOp {
    /// A page of what `account` sent, or, with `height` and `position`, why the op at that place did
    /// not apply.
    Did {
        account: AccountNumber,
        limit: Option<u64>,
        cursor: Option<String>,
        height: Option<u64>,
        position: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolSaid {
    pub json: String,
}
