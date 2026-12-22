//! The agent's dashboard reads: its range, the usage stats of the range and the range before it,
//! the calls behind what was pressed, and the controls both agent layouts share.
mod display;
mod moved;
use crate::Agents;
use chrono::NaiveDate;
pub(crate) use display::{calls, metrics, tabs};
use harness_contract::{UsageFacet, UsageFacets, UsageRecord, UsageStat, UsageStatRow};
pub(crate) use moved::sums;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use view::prelude::*;

pub(crate) const HOUR: u64 = 3_600_000;
pub(crate) const DAY: u64 = 86_400_000;
const BUCKETS_AT_MOST: u64 = 31;
const STEP_HOURS: [u64; 6] = [1, 3, 6, 12, 24, 168];
const TABLE_ROWS: u64 = 10;
const CALLS_WALKED: u64 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Interval {
    pub from: u64,
    pub to: u64,
}

impl Interval {
    pub fn before(self) -> Interval {
        let length = self.to - self.from;
        Interval {
            from: self.from.saturating_sub(length),
            to: self.from,
        }
    }

    pub fn step(self) -> u64 {
        let length = self.to - self.from;
        STEP_HOURS
            .into_iter()
            .map(|hours| hours * HOUR)
            .find(|step| length.div_ceil(*step) <= BUCKETS_AT_MOST)
            .unwrap_or_else(|| length.div_ceil(BUCKETS_AT_MOST).div_ceil(DAY) * DAY)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tab {
    #[default]
    Metrics,
    Conversations,
    Calls,
    Setup,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Metrics, Tab::Conversations, Tab::Calls, Tab::Setup];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Metrics => "Metrics",
            Tab::Conversations => "Conversations",
            Tab::Calls => "Calls",
            Tab::Setup => "Setup",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Tab::Metrics => "metrics",
            Tab::Conversations => "conversations",
            Tab::Calls => "calls",
            Tab::Setup => "setup",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Span {
    Day,
    #[default]
    Week,
    Month,
    Custom,
}

impl Span {
    pub const ALL: [Span; 4] = [Span::Day, Span::Week, Span::Month, Span::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Span::Day => "24 hours",
            Span::Week => "7 days",
            Span::Month => "30 days",
            Span::Custom => "Custom…",
        }
    }

    pub fn word(self) -> Option<&'static str> {
        match self {
            Span::Day => Some("24h"),
            Span::Week => Some("7d"),
            Span::Month => Some("30d"),
            Span::Custom => None,
        }
    }

    fn length(self) -> Option<u64> {
        match self {
            Span::Day => Some(DAY),
            Span::Week => Some(7 * DAY),
            Span::Month => Some(30 * DAY),
            Span::Custom => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Table {
    Models,
    Tools,
    Egress,
    Reasons,
    Conversations,
}

impl Table {
    pub const ALL: [Table; 5] = [
        Table::Models,
        Table::Tools,
        Table::Egress,
        Table::Reasons,
        Table::Conversations,
    ];

    fn facets(self) -> UsageFacets {
        match self {
            Table::Models => UsageFacets::Models,
            Table::Tools => UsageFacets::Tools,
            Table::Egress => UsageFacets::Egress,
            Table::Reasons => UsageFacets::Reasons,
            Table::Conversations => UsageFacets::Conversations,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Filter {
    pub facet: Option<UsageFacet>,
    pub interval: Interval,
    pub label: String,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct State {
    pub agent: Option<u64>,
    pub tab: Tab,
    pub span: Span,
    pub from: TextField,
    pub to: TextField,
    pub interval: Option<Interval>,
    pub problem: Option<String>,
    pub shown: Vec<(Table, u64)>,
    pub open: BTreeSet<u64>,
    #[serde(skip)]
    pub filter: Option<Filter>,
    #[serde(skip)]
    pub walked: Vec<Option<Vec<u8>>>,
    #[serde(skip)]
    pub data: Reread<Dashboard>,
    #[serde(skip)]
    pub calls: Reread<Calls>,
    #[serde(skip)]
    pub moved: moved::Moved,
    #[serde(skip)]
    pub reading: Option<Task<()>>,
    // the times of the records written since the calls were read, from the first to the last
    #[serde(skip)]
    pub recorded: Option<(u64, u64)>,
    #[serde(skip)]
    pub reading_calls: Option<Task<()>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ranked {
    pub rows: Vec<UsageStatRow>,
    pub more: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dashboard {
    pub agent: u64,
    pub interval: Interval,
    pub step: u64,
    pub whole: UsageStat,
    pub before: UsageStat,
    pub series: Vec<(u64, UsageStat)>,
    pub tables: Vec<(Table, Ranked)>,
    pub complete: bool,
}

impl Dashboard {
    pub fn table(&self, table: Table) -> Option<&Ranked> {
        self.tables
            .iter()
            .find(|(each, _)| *each == table)
            .map(|(_, ranked)| ranked)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Calls {
    pub agent: u64,
    pub filter: Option<Filter>,
    pub after: Option<Vec<u8>>,
    pub records: Vec<UsageRecord>,
    pub next: Option<Vec<u8>>,
    pub oldest: Option<u64>,
}

fn date(millis: u64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(millis as i64)
        .unwrap_or_default()
        .date_naive()
}

fn millis(date: NaiveDate) -> Option<u64> {
    u64::try_from(date.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis()).ok()
}

pub(crate) fn ending(span: Span, now: u64) -> Option<Interval> {
    let length = span.length().filter(|_| now > 0)?;
    let to = now.div_ceil(HOUR) * HOUR;
    Some(Interval {
        from: to.saturating_sub(length),
        to,
    })
}

impl State {
    fn select(&mut self, interval: Interval) {
        self.interval = Some(interval);
        self.from
            .reset(date(interval.from).format("%Y-%m-%d").to_string());
        self.to
            .reset(date(interval.to).format("%Y-%m-%d").to_string());
        self.problem = None;
        self.filter = None;
        self.walked.clear();
        self.open.clear();
    }

    pub fn shown(&self, table: Table) -> u64 {
        rows_of(&self.shown, table)
    }
}

fn rows_of(shown: &[(Table, u64)], table: Table) -> u64 {
    shown
        .iter()
        .find(|(each, _)| *each == table)
        .map_or(TABLE_ROWS, |(_, rows)| *rows)
}

async fn stats(
    host: &Host,
    agent: u64,
    interval: Interval,
    facets: UsageFacets,
    step: Option<u64>,
    limit: u64,
) -> Result<(Ranked, bool), Error> {
    let answer = host
        .query(harness_contract::ask::UsageStats {
            agent,
            from: interval.from,
            to: interval.to,
            facets,
            step,
            spreads: Some(true),
            page: harness_contract::PageRequest::first(limit),
        })
        .await?;
    let ranked = Ranked {
        more: answer.rows.next.is_some(),
        rows: answer.rows.items,
    };
    Ok((ranked, answer.complete))
}

fn one(ranked: Ranked) -> UsageStat {
    ranked
        .rows
        .into_iter()
        .next()
        .map(|row| row.stat)
        .unwrap_or_default()
}

async fn load(
    host: Host,
    agent: u64,
    interval: Interval,
    shown: Vec<(Table, u64)>,
) -> Result<Dashboard, Error> {
    let step = interval.step();
    let buckets = (interval.to - interval.from).div_ceil(step) + 1;
    let tables = futures::future::try_join_all(Table::ALL.map(|table| {
        let host = &host;
        let rows = rows_of(&shown, table);
        async move {
            let (ranked, _) = stats(host, agent, interval, table.facets(), None, rows).await?;
            Ok::<_, Error>((table, ranked))
        }
    }));
    let (whole, before, series, tables) = futures::try_join!(
        stats(&host, agent, interval, UsageFacets::Whole, None, 1),
        stats(&host, agent, interval.before(), UsageFacets::Whole, None, 1),
        stats(
            &host,
            agent,
            interval,
            UsageFacets::Whole,
            Some(step),
            buckets
        ),
        tables,
    )?;
    let complete = whole.1;
    Ok(Dashboard {
        agent,
        interval,
        step,
        whole: one(whole.0),
        before: one(before.0),
        series: series
            .0
            .rows
            .into_iter()
            .map(|row| (row.start, row.stat))
            .collect(),
        tables,
        complete,
    })
}

async fn walk(
    host: Host,
    agent: u64,
    filter: Option<Filter>,
    interval: Interval,
    after: Option<Vec<u8>>,
) -> Result<Calls, Error> {
    let shown = filter.as_ref().map_or(interval, |filter| filter.interval);
    let answer = host
        .query(harness_contract::ask::UsageCalls {
            agent,
            from: shown.from,
            to: shown.to,
            facet: filter.as_ref().and_then(|filter| filter.facet.clone()),
            page: harness_contract::PageRequest::resume(after.clone(), CALLS_WALKED),
        })
        .await?;
    Ok(Calls {
        agent,
        filter,
        after,
        oldest: answer.records.items.last().map(|record| record.time),
        records: answer.records.items,
        next: answer.records.next,
    })
}

impl Agents {
    fn usage_interval(&mut self) -> Option<Interval> {
        if self.usage.interval.is_none() {
            let interval = ending(self.usage.span, self.now.get())?;
            self.usage.select(interval);
        }
        self.usage.interval
    }

    pub(crate) fn read_usage(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.screen.agent() else {
            return;
        };
        self.usage.agent = Some(agent);
        if self.now.get() == 0 {
            return;
        }
        let Some(interval) = self.usage_interval() else {
            return;
        };
        let shown = self.usage.shown.clone();
        self.usage.reading = None;
        self.usage.moved = moved::Moved::default();
        cx.reread_then(
            self,
            |view| &mut view.usage.data,
            move |_, cx| load(cx.host(), agent, interval, shown),
            Self::read_usage,
            Self::read_usage_moved,
        );
        if self.usage.tab == Tab::Calls {
            self.read_calls(cx);
        }
    }

    pub(crate) fn read_calls(&mut self, cx: &mut Context<Self>) {
        let Some(agent) = self.screen.agent() else {
            return;
        };
        let Some(interval) = self.usage.interval else {
            return;
        };
        let filter = self.usage.filter.clone();
        let after = self.usage.walked.last().cloned().flatten();
        self.usage.reading_calls = None;
        self.usage.recorded = None;
        cx.reread_then(
            self,
            |view| &mut view.usage.calls,
            move |_, cx| walk(cx.host(), agent, filter, interval, after),
            Self::read_calls,
            Self::read_calls_moved,
        );
    }

    pub(crate) fn usage_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.usage.tab = tab;
        if tab == Tab::Calls {
            self.read_calls(cx);
        }
        cx.notify();
    }

    pub(crate) fn usage_span(&mut self, span: Span, cx: &mut Context<Self>) {
        self.usage.span = span;
        if let Some(interval) = ending(span, self.now.get()) {
            self.usage.select(interval);
            self.read_usage(cx);
        }
        cx.notify();
    }

    pub(crate) fn usage_apply(&mut self, cx: &mut Context<Self>) {
        let parse = |text: String| {
            NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
                .ok()
                .and_then(millis)
        };
        let interval = parse(self.usage.from.text())
            .zip(parse(self.usage.to.text()))
            .filter(|(from, to)| from < to);
        match interval {
            Some((from, to)) => {
                self.usage.select(Interval { from, to });
                self.read_usage(cx);
            }
            None => {
                self.usage.problem =
                    Some("Use YYYY-MM-DD dates, with End after Start. Dates are UTC.".into())
            }
        }
        cx.notify();
    }

    pub(crate) fn usage_refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(interval) = ending(self.usage.span, self.now.get()) {
            let filter = self.usage.filter.take();
            self.usage.select(interval);
            self.usage.filter = filter;
        }
        self.read_usage(cx);
        cx.notify();
    }

    pub(crate) fn usage_more(&mut self, table: Table, cx: &mut Context<Self>) {
        let rows = self.usage.shown(table) + TABLE_ROWS;
        self.usage.shown.retain(|(each, _)| *each != table);
        self.usage.shown.push((table, rows));
        self.read_usage(cx);
        cx.notify();
    }

    pub(crate) fn usage_filter(&mut self, filter: Option<Filter>, cx: &mut Context<Self>) {
        self.usage.filter = filter;
        self.usage.walked.clear();
        self.usage.open.clear();
        self.usage_tab(Tab::Calls, cx);
    }

    pub(crate) fn usage_older(&mut self, cx: &mut Context<Self>) {
        if let Some(next) = self
            .usage
            .calls
            .ready()
            .and_then(|calls| calls.next.clone())
        {
            self.usage.walked.push(Some(next));
            self.read_calls(cx);
        }
        cx.notify();
    }

    pub(crate) fn usage_newest(&mut self, cx: &mut Context<Self>) {
        self.usage.walked.clear();
        self.read_calls(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
