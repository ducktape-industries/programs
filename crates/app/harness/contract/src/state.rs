use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Kind, Map, Owned};

pub const CONVERSATIONS: Map<AccountNumber, Owned<Conversations>> = Map::new("conversations/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Conversations {
    pub manager: AccountNumber,
    pub rev: u64,
}

impl Kind for Conversations {
    const KIND: &'static str = "harness.agent-conversation";
}
