use crate::Usage;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// One conversation's tokens in one UTC hour, counted in hours since the Unix epoch.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MeterRow {
    pub hour: u64,
    pub agent: u64,
    pub conversation: u64,
    pub usage: Usage,
}
