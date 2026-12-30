//! What the chat_* tools that read rooms send: each tool's arguments as text.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::AccountNumber;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum ToolQuery {
    Channels(ChannelsArgs),
    Members(MembersArgs),
}

/// Whose seat each room says is `account`'s, or the reader's own.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct ChannelsArgs {
    pub name: Option<String>,
    pub account: Option<AccountNumber>,
    pub member: Option<bool>,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct MembersArgs {
    pub channel: String,
    pub limit: Option<u64>,
    pub cursor: Option<String>,
}
