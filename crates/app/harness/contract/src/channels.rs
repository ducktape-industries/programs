use crate::{Asking, ModelKept, Tally, WaitFor};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct InChannel {
    pub channel: String,
    pub conversation: u64,
    pub agent: AccountNumber,
    pub tally: Option<Tally>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadPlace {
    pub conversation: u64,
    pub agent: AccountNumber,
    pub channel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BoundConversation {
    pub conversation: u64,
    pub agent: AccountNumber,
    pub asking: Asking,
    pub opened: u64,
    pub last_time: u64,
    pub kept: Option<ModelKept>,
    pub waiting: Option<WaitFor>,
}
