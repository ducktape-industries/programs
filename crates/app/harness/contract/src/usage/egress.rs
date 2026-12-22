use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageEgress {
    pub service: String,
    pub method: String,
    pub target: String,
    pub started: u64,
    pub answered: u64,
    pub failed: Option<bool>,
    pub status: Option<u16>,
}
