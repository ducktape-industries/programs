pub(crate) mod egress;
pub(crate) mod hours;
pub(crate) mod stats;
mod totals;
use crate::{PageResponse, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use egress::UsageEgress;
pub use hours::{Summed, ThreadHour, UsageHour};
pub use stats::{
    AgentUsageStat, Timing, UsageByAgent, UsageCause, UsageFacet, UsageFacets, UsageNames,
    UsageStat, UsageStatRow, UsageStats, UsageSum,
};
pub use stats::{FacetName, cause_code, facets, named};
pub use totals::{
    AskedOfAModel, CallsOfATool, Paced, PacedSpread, ToolTotal, UsagePace, UsageTotal,
};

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

impl UsageRecord {
    pub fn is_final(&self) -> bool {
        match &self.kind {
            UsageKind::Tool { failed, .. } => failed.is_some() && self.frame.is_some(),
            _ => true,
        }
    }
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsagePage {
    pub records: PageResponse<UsageRecord>,
    pub history_complete: bool,
}
