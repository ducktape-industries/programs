use crate::Usage;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Summed {
    pub usage: Usage,
    pub calls: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageHour {
    pub hour: u64,
    pub agent: u64,
    pub model: String,
    pub provider: Option<String>,
    pub summed: Summed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadHour {
    pub hour: u64,
    pub conversation: u64,
    pub summed: Summed,
}
