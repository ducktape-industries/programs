pub(crate) mod egress;
pub use egress::REQUESTS;
pub(crate) mod hours;
pub use hours::{BY_MODEL, BY_THREAD, PROVIDERS};
pub(crate) mod stats;
use crate::{PageResponse, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use egress::UsageEgress;
pub use hours::{Summed, ThreadHour, UsageHour};
pub use stats::{
    AgentUsageStat, Timing, UsageByAgent, UsageCause, UsageFacet, UsageFacets, UsageStat,
    UsageStatRow, UsageStats, UsageSum,
};
pub use stats::{FILL_DONE, HOURLY, STATS, facet_of, facets, hour_key, hour_of, named};
use store::{Item, Map};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageRecord {
    pub agent: u64,
    pub conversation: u64,
    pub frame: Option<u64>,
    pub event: u64,
    pub height: u64,
    pub time: u64,
    pub started: Option<u64>,
    pub finished: Option<u64>,
    pub kind: UsageKind,
    pub execution: Option<String>,
    pub attribution_known: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageTool {
    pub id: String,
    pub name: String,
    pub server: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum UsageKind {
    Model {
        model: String,
        usage: Usage,
        tools: Vec<UsageTool>,
    },
    Tool {
        id: String,
        name: String,
        failed: Option<bool>,
    },
    Summary {
        model: Option<String>,
        usage: Option<Usage>,
    },
    Retry {
        reason: String,
    },
    ModelFailure {
        reason: String,
    },
    Egress {
        call: String,
        request: UsageEgress,
    },
    ToolRefusal {
        id: String,
        name: String,
    },
}

pub const RECORDS: Map<(u64, u64, u64, u64), UsageRecord> = Map::new("usage/");
pub const COMPLETE: Item<bool> = Item::new("usage-complete");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsagePage {
    pub records: PageResponse<UsageRecord>,
    pub history_complete: bool,
}

pub type UsageKey = (u64, u64, u64, u64);
