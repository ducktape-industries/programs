//! Pure grouping of response usage and independently timed execution evidence.
use super::Interval;
use harness::{Usage, UsageKind, UsageRecord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Group {
    #[default]
    Kind,
    Conversation,
    Model,
}
impl Group {
    pub fn label(self) -> &'static str {
        match self {
            Self::Kind => "Call kind",
            Self::Conversation => "Conversation",
            Self::Model => "Model",
        }
    }
    pub fn key(self, record: &UsageRecord) -> String {
        match self {
            Self::Conversation => format!("Conversation {}", record.conversation),
            Self::Model => match &record.kind {
                UsageKind::Model { model, .. } => model.clone(),
                UsageKind::Summary {
                    model: Some(model), ..
                } => model.clone(),
                _ => "No reported model".into(),
            },
            Self::Kind => match &record.kind {
                UsageKind::Model { .. } => "Model response".into(),
                UsageKind::ToolRefusal { name, .. } => format!("Refused tool · {name}"),
                UsageKind::Tool { name, .. } => format!("Tool · {name}"),
                UsageKind::Summary { .. } => "Summary".into(),
                UsageKind::Retry { .. } => "Retry".into(),
                UsageKind::ModelFailure { .. } => "Model failure".into(),
                UsageKind::Egress { request, .. } => {
                    format!("Egress · {} · {}", request.service, request.method)
                }
            },
        }
    }
}

#[derive(Default)]
pub(crate) struct Totals {
    pub usage: Usage,
    pub events: u64,
    pub unattributed: u64,
    pub responses: u64,
    pub generated_tools: u64,
    pub provider_tools: u64,
    pub refusals: u64,
    pub tools: u64,
    pub summaries: u64,
    pub retries: u64,
    pub egress: u64,
    pub failures: u64,
    pub unknown_outcomes: u64,
    pub unknown_tokens: u64,
    pub work_ms: u64,
    pub untimed_work: u64,
    pub egress_ms: u64,
}
impl Totals {
    fn add(&mut self, record: &UsageRecord) {
        if !record.attribution_known {
            self.unattributed += 1;
            return;
        }
        self.events += 1;
        let usage = match &record.kind {
            UsageKind::Model { usage, tools, .. } => {
                self.generated_tools += tools.len() as u64;
                self.provider_tools += tools.iter().filter(|tool| tool.server).count() as u64;
                self.responses += 1;
                Some(*usage)
            }
            UsageKind::Summary { usage, .. } => {
                self.summaries += 1;
                if usage.is_none() {
                    self.unknown_tokens += 1;
                }
                *usage
            }
            UsageKind::ToolRefusal { .. } => {
                self.refusals += 1;
                self.failures += 1;
                None
            }
            UsageKind::Tool { failed, .. } => {
                self.tools += 1;
                self.outcome(*failed);
                None
            }
            UsageKind::Retry { .. } => {
                self.retries += 1;
                None
            }
            UsageKind::ModelFailure { .. } => {
                self.failures += 1;
                None
            }
            UsageKind::Egress { request, .. } => {
                self.egress += 1;
                self.egress_ms += request.answered.saturating_sub(request.started);
                self.outcome(request.failed);
                None
            }
        };
        if let Some(usage) = usage {
            self.usage.input += usage.input;
            self.usage.output += usage.output;
            self.usage.cache_read += usage.cache_read;
            self.usage.cache_write += usage.cache_write;
        }
        match record.kind {
            UsageKind::Model { .. }
            | UsageKind::Tool { .. }
            | UsageKind::Summary { .. }
            | UsageKind::ModelFailure { .. }
            | UsageKind::Retry { .. } => match record.started.zip(record.finished) {
                Some((start, end)) => self.work_ms += end.saturating_sub(start),
                None => self.untimed_work += 1,
            },
            _ => {}
        }
    }
    fn outcome(&mut self, failed: Option<bool>) {
        match failed {
            Some(true) => self.failures += 1,
            None => self.unknown_outcomes += 1,
            Some(false) => {}
        }
    }
}

#[derive(PartialEq)]
pub(crate) struct Report {
    pub agent: u64,
    pub interval: Interval,
    pub records: Vec<UsageRecord>,
    pub history_complete: bool,
}
impl Report {
    pub fn new(agent: u64, interval: Interval) -> Self {
        Self {
            agent,
            interval,
            records: Vec::new(),
            history_complete: false,
        }
    }
    pub fn totals<'a>(records: impl Iterator<Item = &'a UsageRecord>) -> Totals {
        let mut total = Totals::default();
        for record in records {
            total.add(record);
        }
        total
    }
    pub fn groups(&self, group: Group) -> BTreeMap<String, Totals> {
        let mut groups = BTreeMap::<String, Totals>::new();
        for record in &self.records {
            groups.entry(group.key(record)).or_default().add(record);
        }
        groups
    }
}
