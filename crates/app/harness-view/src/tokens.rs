//! Token use across the network over time, from harness's hourly sums: every agent's by agent or
//! by model, or one agent's by conversation, each following harness's answer while the tab shows.
//! `Split` is the hours as its charts draw them, laid as they land or are split another way.
use std::collections::BTreeMap;

use crate::told::tell;
use crate::{Agents, Screen};
use harness_contract::PageRequest;
use serde::{Deserialize, Serialize};
use view::prelude::*;

pub(crate) const HOUR: u64 = 3_600_000;
const PAGE: u64 = 500;
const LAYERS: usize = 5;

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

    /// The one whose hours are as many as lie in `span`.
    pub fn of(span: u64) -> Range {
        let mut ranges = Range::ALL.into_iter();
        let range = ranges.find(|range| range.hours() * HOUR == span);
        range.unwrap_or_default()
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

/// What was read from the cache of all that a model was given, and all of it.
pub(crate) fn cache_hit(usage: &harness_contract::Usage) -> (u64, u64) {
    let hit = usage.cache_read;
    (hit, usage.input + hit + usage.cache_write)
}

/// Whose tokens a layer of the chart stacks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Whose {
    Conversation(u64),
    Agent(u64),
    Model {
        model: String,
        provider: Option<String>,
    },
}

impl Whose {
    fn of(row: &Row, by: By) -> Whose {
        match (row.conversation, by) {
            (Some(conversation), _) => Whose::Conversation(conversation),
            (None, By::Agent) => Whose::Agent(row.agent),
            (None, By::Model) => {
                let (model, provider) = row.model.clone().unwrap_or_default();
                Whose::Model { model, provider }
            }
        }
    }

    pub(crate) fn key(&self) -> String {
        match self {
            Whose::Conversation(number) | Whose::Agent(number) => number.to_string(),
            Whose::Model { model, .. } => model.clone(),
        }
    }
}

/// The hours as the charts draw them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Split {
    /// Each one's tokens, the most first: a layer each.
    pub ranked: Vec<(Whose, u64)>,
    /// How many more there are, stacked as one layer, and their tokens.
    pub others: Option<(usize, u64)>,
    pub total: u64,
    pub columns: Vec<(u64, Vec<f64>)>,
    pub sums: Vec<(u64, f64)>,
    pub top: f64,
    /// Each hour's `cache_hit`, where a model was given anything in it.
    pub hits: Vec<(u64, (u64, u64))>,
}

impl Split {
    fn of(hours: &Hours, by: By) -> Split {
        let mut totals: BTreeMap<String, (Whose, u64)> = BTreeMap::new();
        for row in &hours.rows {
            let whose = Whose::of(row, by);
            let (_, tokens) = totals.entry(whose.key()).or_insert((whose, 0));
            *tokens += row.tokens;
        }
        let mut ranked: Vec<(Whose, u64)> = totals.into_values().collect();
        ranked.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
        let total = ranked.iter().map(|(_, tokens)| tokens).sum();
        let has_others = ranked.len() > LAYERS + 1;
        let rest = match has_others {
            true => ranked.split_off(LAYERS),
            false => Vec::new(),
        };
        let others = has_others.then(|| {
            let tokens = rest.iter().map(|(_, tokens)| tokens).sum();
            (rest.len(), tokens)
        });
        let layers = ranked.len() + usize::from(has_others);
        let layer_of: BTreeMap<String, usize> = ranked
            .iter()
            .enumerate()
            .map(|(layer, (whose, _))| (whose.key(), layer))
            .collect();
        let mut columns: BTreeMap<u64, Vec<f64>> = (hours.from..hours.to)
            .step_by(HOUR as usize)
            .map(|hour| (hour, vec![0.; layers]))
            .collect();
        let mut hits: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
        for row in &hours.rows {
            let layer = layer_of.get(&Whose::of(row, by).key());
            let layer = layer.copied().unwrap_or(ranked.len());
            if let Some(column) = columns.get_mut(&row.hour) {
                column[layer] += row.tokens as f64;
            }
            let (hit, read) = cache_hit(&row.usage);
            let summed = hits.entry(row.hour).or_default();
            summed.0 += hit;
            summed.1 += read;
        }
        hits.retain(|_, (_, read)| *read > 0);
        let sums: Vec<(u64, f64)> = columns
            .iter()
            .map(|(hour, layers)| (*hour, layers.iter().sum()))
            .collect();
        Split {
            ranked,
            others,
            total,
            top: sums.iter().map(|(_, sum)| *sum).fold(1., f64::max),
            sums,
            columns: columns.into_iter().collect(),
            hits: hits.into_iter().collect(),
        }
    }
}

/// Where a chart is plotted, and the hour a pointer is on in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pointed {
    pub hour: Option<u64>,
    pub plotted: Option<Bounds<Pixels>>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    pub range: Range,
    pub by: By,
    pub agent: Option<u64>,
    #[serde(skip)]
    pub data: Reread<Hours>,
    #[serde(skip)]
    split: Split,
    /// In the chart of the tokens.
    #[serde(skip)]
    pub used: Pointed,
    /// In the chart of the cache's hits.
    #[serde(skip)]
    pub hits: Pointed,
    #[serde(skip)]
    followed: Option<(Option<u64>, (u64, u64))>,
}

fn all(usage: &harness_contract::Usage) -> u64 {
    usage.input + usage.output + usage.cache_read + usage.cache_write
}

/// The hours in `[from, to)` that end with the one under way.
pub(crate) fn window(now: u64, range: Range) -> (u64, u64) {
    let to = now / HOUR * HOUR + HOUR;
    (to - range.hours() * HOUR, to)
}

async fn hours(host: &Host, agent: Option<u64>, from: u64, to: u64) -> Result<Vec<Row>, Error> {
    let page = |after| PageRequest {
        after,
        limit: Some(PAGE),
    };
    let Some(agent) = agent else {
        let every = host
            .query_all(|after| harness_contract::ask::UsageHours {
                from,
                to,
                page: page(after),
            })
            .await?;
        let rows = every.into_iter().map(|row| Row {
            hour: row.hour,
            agent: row.agent,
            tokens: all(&row.summed.usage),
            usage: row.summed.usage,
            model: Some((row.model, row.provider)),
            conversation: None,
        });
        return Ok(rows.collect());
    };
    let one = host
        .query_all(|after| harness_contract::ask::UsageThreadHours {
            agent,
            from,
            to,
            page: page(after),
        })
        .await?;
    let rows = one.into_iter().map(|row| Row {
        hour: row.hour,
        agent,
        tokens: all(&row.summed.usage),
        usage: row.summed.usage,
        model: None,
        conversation: Some(row.conversation),
    });
    Ok(rows.collect())
}

async fn load(host: Host, agent: Option<u64>, (from, to): (u64, u64)) -> Result<Hours, Error> {
    let current = to - HOUR;
    let over = hours(&host, agent, from, current);
    let (mut rows, now) = futures::try_join!(over, hours(&host, agent, current, to))?;
    rows.extend(now);
    Ok(Hours {
        agent,
        from,
        to,
        rows,
    })
}

impl State {
    fn follow(&mut self, span: Option<(u64, u64)>, cx: &mut Context<Self>) {
        let asked = span.map(|span| (self.agent, span));
        if self.followed == asked {
            return;
        }
        self.followed = asked;
        match asked {
            Some(_) => self.read(cx),
            None => self.data.rest(),
        }
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let Some((agent, span)) = self.followed else {
            return;
        };
        cx.reread_then(
            self,
            |tokens| &mut tokens.data,
            move |_, reading| load(reading.host(), agent, span),
            Self::read,
            |tokens, _| tokens.lay(),
        );
    }

    fn lay(&mut self) {
        let hours = self.data.ready();
        let split = hours.map(|hours| Split::of(hours, self.by));
        self.split = split.unwrap_or_default();
    }

    /// The hours of the range and the agent picked, once they are read.
    pub(crate) fn shown(&self) -> Option<(&Hours, &Split)> {
        let hours = self.data.ready()?;
        let length = hours.to.saturating_sub(hours.from);
        let is_picked = hours.agent == self.agent && length == self.range.hours() * HOUR;
        is_picked.then_some((hours, &self.split))
    }

    fn point(
        &mut self,
        chart: fn(&mut Self) -> &mut Pointed,
        to: impl FnOnce(&mut Pointed),
        cx: &mut Context<Self>,
    ) {
        let pointed = chart(self);
        let was = *pointed;
        to(pointed);
        if *pointed != was {
            cx.notify();
        }
    }
}

impl Agents {
    /// The Stats screen reads the hours up to now, and those of a later one once it is another hour.
    pub(crate) fn follow_stats(&mut self, cx: &mut Context<Self>) {
        let stands = self.now > 0 && self.active_screen() == Screen::Stats;
        let range = self.tokens().range;
        let span = stands.then(|| window(self.now, range));
        tell(&self.tokens, cx, |tokens, cx| tokens.follow(span, cx));
        tell(&self.stats, cx, |stats, cx| stats.follow(span, cx));
    }

    pub(crate) fn tokens_range(&mut self, range: Range, cx: &mut Context<Self>) {
        tell(&self.tokens, cx, |tokens, cx| {
            tokens.range = range;
            tokens.used.hour = None;
            tokens.hits.hour = None;
            cx.notify();
        });
        self.follow_stats(cx);
    }

    pub(crate) fn tokens_by(&mut self, by: By, cx: &mut Context<Self>) {
        tell(&self.tokens, cx, |tokens, cx| {
            tokens.by = by;
            tokens.lay();
            cx.notify();
        });
    }

    pub(crate) fn tokens_of(&mut self, agent: Option<u64>, cx: &mut Context<Self>) {
        tell(&self.tokens, cx, |tokens, cx| {
            tokens.agent = agent;
            tokens.used.hour = None;
            cx.notify();
        });
        self.follow_stats(cx);
    }

    pub(crate) fn tokens_pointed(
        &mut self,
        chart: fn(&mut State) -> &mut Pointed,
        picked: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let hour = picked.map(|time| time / HOUR * HOUR);
        tell(&self.tokens, cx, |tokens, cx| {
            tokens.point(chart, |pointed| pointed.hour = hour, cx)
        });
    }

    pub(crate) fn tokens_plotted(
        &mut self,
        chart: fn(&mut State) -> &mut Pointed,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        tell(&self.tokens, cx, |tokens, cx| {
            tokens.point(chart, |pointed| pointed.plotted = Some(bounds), cx)
        });
    }
}
