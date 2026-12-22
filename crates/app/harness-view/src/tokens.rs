//! Token use across the network over time, from harness's hourly sums: every agent's by agent or
//! by model, or one agent's by conversation, the current hour read again as usage is recorded.
use crate::{Agents, Screen};
use harness_contract::PageRequest;
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub(crate) const HOUR: u64 = 3_600_000;
const PAGE: u64 = 500;

/// How many hours back the chart reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Range {
    /// The last 24 hours.
    #[default]
    Day,
    /// The last 7 days.
    Week,
}

impl Range {
    pub const ALL: [Range; 2] = [Range::Day, Range::Week];

    pub fn hours(self) -> u64 {
        match self {
            Range::Day => 24,
            Range::Week => 168,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Range::Day => "day",
            Range::Week => "week",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Range::Day => "24 hours",
            Range::Week => "7 days",
        }
    }
}

/// What every agent's columns are split by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum By {
    /// Each agent.
    #[default]
    Agent,
    /// Each model, with its provider.
    Model,
}

impl By {
    pub const ALL: [By; 2] = [By::Agent, By::Model];

    pub fn key(self) -> &'static str {
        match self {
            By::Agent => "agent",
            By::Model => "model",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            By::Agent => "By agent",
            By::Model => "By model",
        }
    }
}

/// One hour's tokens: of one agent on one model (with its provider when known), or of one of an
/// agent's conversations.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub hour: u64,
    pub agent: u64,
    pub model: Option<(String, Option<String>)>,
    pub conversation: Option<u64>,
    pub tokens: u64,
    pub usage: harness_contract::Usage,
}

/// The rows of the hours in `[from, to)`: every agent's, or one agent's conversations.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Hours {
    pub agent: Option<u64>,
    pub from: u64,
    pub to: u64,
    pub rows: Vec<Row>,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct State {
    pub range: Range,
    pub by: By,
    pub agent: Option<u64>,
    #[serde(skip)]
    pub data: Reread<Hours>,
    #[serde(skip)]
    pub picked: Option<u64>,
    #[serde(skip)]
    pub plotted: Option<Bounds<Pixels>>,
}

fn all(usage: &harness_contract::Usage) -> u64 {
    usage.input + usage.output + usage.cache_read + usage.cache_write
}

pub(crate) fn window(now: u64, range: Range) -> (u64, u64) {
    let to = now / HOUR * HOUR + HOUR;
    (to - range.hours() * HOUR, to)
}

async fn load(
    host: Host,
    agent: Option<u64>,
    (from, to): (u64, u64),
    start: u64,
    mut rows: Vec<Row>,
) -> Result<Hours, Error> {
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let next = match agent {
            None => {
                let asked = harness_contract::ask::UsageHours {
                    from: start,
                    to,
                    page,
                };
                let answer = host.query(asked).await?;
                rows.extend(answer.items.into_iter().map(|row| Row {
                    hour: row.hour,
                    agent: row.agent,
                    tokens: all(&row.summed.usage),
                    usage: row.summed.usage,
                    model: Some((row.model, row.provider)),
                    conversation: None,
                }));
                answer.next
            }
            Some(agent) => {
                let asked = harness_contract::ask::UsageThreadHours {
                    agent,
                    from: start,
                    to,
                    page,
                };
                let answer = host.query(asked).await?;
                rows.extend(answer.items.into_iter().map(|row| Row {
                    hour: row.hour,
                    agent,
                    tokens: all(&row.summed.usage),
                    usage: row.summed.usage,
                    model: None,
                    conversation: Some(row.conversation),
                }));
                answer.next
            }
        };
        match next {
            None => break,
            next => after = next,
        }
    }
    Ok(Hours {
        agent,
        from,
        to,
        rows,
    })
}

impl Agents {
    pub(crate) fn read_tokens(&mut self, cx: &mut Context<Self>) {
        let now = self.now.get();
        let unread = now == 0 || self.active_screen() != Screen::Stats;
        if unread {
            return;
        }
        let (agent, range) = (self.tokens.agent, self.tokens.range);
        let (from, to) = window(now, range);
        let current = to - HOUR;
        let kept = self.tokens.data.ready().filter(|hours| {
            let same = hours.agent == agent && hours.from == from;
            same && hours.to == to
        });
        let (start, rows) = match kept {
            Some(hours) => {
                let older = hours.rows.iter().filter(|row| row.hour < current);
                (current, older.cloned().collect())
            }
            None => (from, Vec::new()),
        };
        cx.reread(
            self,
            |view| &mut view.tokens.data,
            move |_, cx| load(cx.host(), agent, (from, to), start, rows),
            Self::read_tokens,
        );
    }

    pub(crate) fn tokens_ticked(&mut self, cx: &mut Context<Self>) {
        let (_, to) = window(self.now.get(), self.tokens.range);
        let due = match &*self.tokens.data {
            Loadable::Idle => true,
            Loadable::Ready(hours) => hours.to != to,
            _ => false,
        };
        if due {
            self.read_tokens(cx);
        }
    }

    pub(crate) fn tokens_range(&mut self, range: Range, cx: &mut Context<Self>) {
        self.tokens.range = range;
        self.tokens.picked = None;
        self.stats.picked = None;
        cx.notify();
        self.read_tokens(cx);
        self.read_stats(cx);
    }

    pub(crate) fn tokens_by(&mut self, by: By, cx: &mut Context<Self>) {
        self.tokens.by = by;
        cx.notify();
    }

    pub(crate) fn tokens_of(&mut self, agent: Option<u64>, cx: &mut Context<Self>) {
        self.tokens.agent = agent;
        self.tokens.picked = None;
        cx.notify();
        self.read_tokens(cx);
    }

    pub(crate) fn tokens_picked(&mut self, picked: Option<u64>, cx: &mut Context<Self>) {
        let hour = picked.map(|time| time / HOUR * HOUR);
        if self.tokens.picked != hour {
            self.tokens.picked = hour;
            cx.notify();
        }
    }

    pub(crate) fn tokens_plotted(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.tokens.plotted != Some(bounds) {
            self.tokens.plotted = Some(bounds);
            cx.notify();
        }
    }
}
