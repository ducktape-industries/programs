//! Node-local slow-block measurements, with explicit observation and retention metadata.
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlowBlocksAsk {
    pub since: u64,
    pub before: Option<u64>,
    pub limit: u32,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlowBlocksPage {
    pub observed_at_ms: u64,
    pub node_started_at_ms: u64,
    pub node_started_at_height: u64,
    pub tip_height: u64,
    pub block_time_ms: u64,
    pub oldest_remembered: Option<u64>,
    pub blocks: Vec<SlowBlock>,
    pub next_before: Option<u64>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlowBlock {
    pub height: u64,
    pub total_ms: u64,
    pub behind_ms: u64,
    pub commands: u64,
    pub commands_ms: u64,
    pub executing_ms: u64,
    pub committing_ms: u64,
    pub verifying_ms: u64,
    pub publishing_ms: u64,
    pub recording_ms: u64,
    pub proposer_ms: u64,
    pub history_ms: u64,
    pub receipting_ms: u64,
    pub seating_ms: u64,
    pub snapshot_ms: u64,
    pub slowest: Option<SlowestTransaction>,
    pub commit_step: Option<SlowestCommitStep>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlowestTransaction {
    pub ms: u64,
    pub program: String,
    pub position: u32,
    pub tx: String,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct SlowestCommitStep {
    pub step: String,
    pub program: Option<String>,
    pub ms: u64,
}
