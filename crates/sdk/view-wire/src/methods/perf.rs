//! What the app's perf registry holds for each view it runs (`perf.views`), a page at a time, and
//! the hold that keeps the registry recording while a view watches (`perf.record`).
use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PerfAsk {
    pub after: Option<Seat>,
    pub limit: u32,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Seat {
    pub program: String,
    pub instance: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct PerfPage {
    pub recording: bool,
    pub app_memory: Option<u64>,
    pub views: Vec<ViewCost>,
    pub next: Option<Seat>,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct ViewCost {
    pub seat: Seat,
    pub memory: Option<u64>,
    pub fuel: Samples,
    pub tick_micros: Samples,
    pub frame_bytes: Samples,
    pub events_bytes: Samples,
    pub render_micros: Samples,
    pub host_calls: Vec<HostCalls>,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    BorshSerialize,
    BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct Samples {
    pub n: u64,
    pub sum: u64,
    pub max: u64,
}

#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[cfg_attr(feature = "schema", derive(borsh::BorshSchema))]
pub struct HostCalls {
    pub kind: String,
    pub micros: Samples,
}
