use super::*;

pub const EVIDENCE: Map<Key, Observations> = Map::new("observations/");
pub const CHECKS: Map<(Vec<u8>, Key), Check> = Map::new("measure/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Check {
    pub account: Registered,
    pub since: u64,
    pub height: u64,
}
