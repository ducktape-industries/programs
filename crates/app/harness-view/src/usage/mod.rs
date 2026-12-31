//! The agent's dashboard reads: its range, the usage stats of the range and the range before it,
//! the calls behind what was pressed, and the controls both agent layouts share. What is over and
//! what is still being spent are asked apart: a call sends the sums it adds to and no other.
mod display;
use crate::told::tell;
use crate::{Agents, Look};
use chrono::NaiveDate;
pub(crate) use display::{calls, metrics, tabs};
use harness_contract::{UsageFacet, UsageFacets, UsageRecord, UsageStat, UsageStatRow, UsageSum};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeSet;
use view::prelude::*;

pub(crate) const HOUR: u64 = 3_600_000;
pub(crate) const DAY: u64 = 86_400_000;
const BUCKETS_AT_MOST: u64 = 31;
const STEP_HOURS: [u64; 6] = [1, 3, 6, 12, 24, 168];
const TABLE_ROWS: u64 = 10;
const CALLS_WALKED: u64 = 200;
pub(crate) const CALLS_AHEAD: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Interval {
    pub from: u64,
    pub to: u64,
}

impl Interval {
    pub(crate) fn key(of: Option<Interval>) -> String {
        of.map_or_else(String::new, |of| format!("{}-{}", of.from, of.to))
    }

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

    fn parted(self, at: u64) -> (Option<Interval>, Option<Interval>) {
        let at = at.clamp(self.from, self.to);
        let part = |from, to| (from < to).then_some(Interval { from, to });
        (part(self.from, at), part(at, self.to))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Tab {
    #[default]
    Metrics,
    Conversations,
    Calls,
    Setup,
    Record,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Metrics,
        Tab::Conversations,
        Tab::Calls,
        Tab::Setup,
        Tab::Record,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Metrics => say!(metrics),
            Tab::Conversations => say!(conversations),
            Tab::Calls => say!(calls),
            Tab::Setup => say!(setup),
            Tab::Record => say!(work),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Tab::Metrics => "metrics",
            Tab::Conversations => "conversations",
            Tab::Calls => "calls",
            Tab::Setup => "setup",
            Tab::Record => "work",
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
            Span::Day => say!(n24_hours),
            Span::Week => say!(n7_days),
            Span::Month => say!(n30_days),
            Span::Custom => say!(custom),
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
    pub fn word(self) -> &'static str {
        match self {
            Table::Models => "models",
            Table::Tools => "tools",
            Table::Egress => "network",
            Table::Reasons => "reasons",
            Table::Conversations => "conversations",
        }
    }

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

const REFRESH: &str = "usage-refresh";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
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
    pub count: Reread<u64>,
    #[serde(skip)]
    pub data: Reread<Dashboard>,
    #[serde(skip)]
    pub calls: Reread<Calls>,
    /// Whether Refresh was pressed and its figures are not read yet.
    #[serde(skip)]
    refreshes: bool,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    reached: Option<(Walk, usize)>,
    #[serde(skip)]
    tip: u64,
    #[serde(skip)]
    followed: Option<u64>,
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

/// One page of an agent's calls: those of a range, the newest ones or the ones after a cursor.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Walk {
    pub agent: u64,
    pub interval: Interval,
    pub after: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Calls {
    pub of: Walk,
    pub records: Vec<UsageRecord>,
    pub next: Option<Vec<u8>>,
}

fn place(record: &UsageRecord) -> (u64, u64, u64) {
    (record.time, record.conversation, record.event)
}

impl Calls {
    pub fn shown(&self, filter: Option<&Filter>) -> impl Iterator<Item = &UsageRecord> {
        let facet = filter.and_then(|filter| filter.facet.as_ref());
        self.records
            .iter()
            .filter(move |record| facet.is_none_or(|facet| UsageFacet::of(record).contains(facet)))
    }

    fn grows_from(&self) -> Option<u64> {
        let newest = self.records.first().map(|record| record.time);
        let newest = newest.unwrap_or(self.of.interval.from);
        self.of.after.is_none().then_some(newest)
    }

    fn read(&mut self, records: Vec<UsageRecord>) {
        let grows_from = self.grows_from();
        for record in records {
            let held = (self.records.iter_mut()).find(|held| place(held) == place(&record));
            match held {
                Some(held) => *held = record,
                None if grows_from.is_some_and(|from| record.time >= from) => {
                    self.records.push(record);
                }
                None => {}
            }
        }
        self.records.sort_by_key(|record| Reverse(place(record)));
    }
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
    fn turns_to(&mut self, interval: Option<Interval>, filter: Option<Filter>) {
        let (figures_over, calls_over) = (self.interval, self.listed_over());
        (self.interval, self.filter) = (interval, filter);
        if figures_over != self.interval {
            self.data.set_aside();
        }
        if calls_over != self.listed_over() {
            self.calls.set_aside();
        }
    }

    fn select(&mut self, interval: Interval, filter: Option<Filter>) {
        self.turns_to(Some(interval), filter);
        self.from
            .reset(date(interval.from).format("%Y-%m-%d").to_string());
        self.to
            .reset(date(interval.to).format("%Y-%m-%d").to_string());
        self.problem = None;
        self.walked.clear();
        self.open.clear();
    }

    pub(crate) fn listed_over(&self) -> Option<Interval> {
        let filtered = self.filter.as_ref().map(|filter| filter.interval);
        filtered.or(self.interval)
    }

    /// The figures of the range picked, once they are read.
    pub(crate) fn dashboard(&self, agent: u64) -> Option<&Dashboard> {
        let data = self.data.ready()?;
        (data.agent == agent && Some(data.interval) == self.interval).then_some(data)
    }

    /// How many calls the range holds: as the figures count them while they are drawn, so the two
    /// never disagree.
    pub(crate) fn counted(&self) -> Option<u64> {
        let agent = self.followed.filter(|_| self.draws_metrics());
        let figures = agent.and_then(|agent| self.dashboard(agent));
        let drawn = figures.map(|figures| figures.whole.calls());
        drawn.or_else(|| self.count.ready().copied())
    }

    pub fn listed(&self, agent: u64) -> Option<&Calls> {
        let range = self.listed_over();
        let calls = self.calls.ready()?;
        let is_of_these = (calls.of.agent == agent) & (Some(calls.of.interval) == range);
        is_of_these.then_some(calls)
    }

    pub(crate) fn drawn(&self, calls: &Calls, stands_at: usize) -> usize {
        let came_to = self.came_to(calls).max(stands_at);
        (came_to / CALLS_AHEAD + 2) * CALLS_AHEAD
    }

    fn came_to(&self, calls: &Calls) -> usize {
        let reached = self.reached.as_ref().filter(|(of, _)| *of == calls.of);
        reached.map_or(0, |(_, at)| *at)
    }

    pub fn shown(&self, table: Table) -> u64 {
        self.shown
            .iter()
            .find(|(each, _)| *each == table)
            .map_or(TABLE_ROWS, |(_, rows)| *rows)
    }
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

fn one(rows: Vec<UsageStatRow>) -> UsageStat {
    let first = rows.into_iter().next();
    first.map(|row| row.stat).unwrap_or_default()
}

pub(crate) async fn sum(
    host: &Host,
    agent: u64,
    facet: UsageFacet,
    interval: Interval,
    spreads: bool,
) -> Result<UsageStat, Error> {
    let asked = UsageSum {
        agent,
        facet,
        from: interval.from,
        to: interval.to,
    };
    let answer = host
        .query(harness_contract::ask::UsageSums {
            sums: vec![asked],
            spreads: Some(spreads),
            page: harness_contract::PageRequest::first(1),
        })
        .await?;
    Ok(one(answer.rows.items))
}

async fn count(host: Host, agent: u64, interval: Interval, now: u64) -> Result<u64, Error> {
    let (over, spent) = interval.parted(now / HOUR * HOUR);
    let parts = over.into_iter().chain(spent);
    let parts = parts.map(|part| sum(&host, agent, UsageFacet::Whole, part, false));
    let parts = futures::future::try_join_all(parts).await?;
    Ok(parts.iter().map(UsageStat::calls).sum())
}

async fn names(
    host: &Host,
    agent: u64,
    interval: Interval,
    facets: UsageFacets,
) -> Result<Vec<UsageFacet>, Error> {
    let (mut named, mut after) = (Vec::new(), None);
    loop {
        let answer = host
            .query(harness_contract::ask::UsageNames {
                agent,
                from: interval.from,
                to: interval.to,
                facets,
                after,
                limit: None,
            })
            .await?;
        named.extend(answer.facets);
        match answer.next {
            None => return Ok(named),
            next => after = next,
        }
    }
}

async fn ranked(
    host: &Host,
    agent: u64,
    (over, now): (Option<Interval>, Option<Interval>),
    facets: UsageFacets,
    limit: u64,
) -> Result<Ranked, Error> {
    let before = async {
        match over {
            Some(over) => Ok(stats(host, agent, over, facets, None, limit).await?.0),
            None => Ok(Ranked::default()),
        }
    };
    let used = async {
        match now {
            Some(now) => names(host, agent, now, facets).await,
            None => Ok(Vec::new()),
        }
    };
    let (mut ranked, used) = futures::try_join!(before, used)?;
    let summed = now.into_iter().flat_map(|now| {
        let ranked = &ranked;
        used.iter().map(move |facet| async move {
            let held = ranked.rows.iter().find(|row| row.facet == *facet);
            let unread = over.filter(|_| held.is_none() && ranked.more);
            let before = async {
                match unread {
                    Some(over) => sum(host, agent, facet.clone(), over, true).await,
                    None => Ok(held.map(|row| row.stat.clone()).unwrap_or_default()),
                }
            };
            let spent = sum(host, agent, facet.clone(), now, true);
            let (mut stat, spent) = futures::try_join!(before, spent)?;
            stat.merge(&spent);
            Ok::<_, Error>(UsageStatRow {
                start: over.unwrap_or(now).from,
                facet: facet.clone(),
                stat,
            })
        })
    });
    let summed = futures::future::try_join_all(summed).await?;
    ranked.rows.retain(|row| !used.contains(&row.facet));
    ranked.rows.extend(summed);
    ranked.rows.sort_by(|a, b| {
        (b.stat.tokens(), b.stat.calls())
            .cmp(&(a.stat.tokens(), a.stat.calls()))
            .then_with(|| a.facet.cmp(&b.facet))
    });
    ranked.more |= ranked.rows.len() as u64 > limit;
    ranked.rows.truncate(limit as usize);
    Ok(ranked)
}

async fn load(
    host: Host,
    agent: u64,
    interval: Interval,
    now: u64,
    shown: Vec<(Table, u64)>,
) -> Result<Dashboard, Error> {
    let step = interval.step();
    let first = interval.from / HOUR * HOUR;
    let hour = now / HOUR * HOUR;
    let bucket = first + hour.saturating_sub(first) / step * step;
    let buckets = (interval.to - interval.from).div_ceil(step) + 1;
    let (host, whole) = (&host, UsageFacets::Whole);
    let limit = |table: Table| {
        shown
            .iter()
            .find(|(each, _)| *each == table)
            .map_or(TABLE_ROWS, |(_, rows)| *rows)
    };
    let tables = futures::future::try_join_all(Table::ALL.map(|table| {
        let rows = ranked(
            host,
            agent,
            interval.parted(hour),
            table.facets(),
            limit(table),
        );
        async move { Ok::<_, Error>((table, rows.await?)) }
    }));
    let (over, spent) = interval.parted(bucket);
    let series = (over.into_iter().chain(spent))
        .map(|part| stats(host, agent, part, whole, Some(step), buckets));
    let (before, series, tables) = futures::try_join!(
        stats(host, agent, interval.before(), whole, None, 1),
        futures::future::try_join_all(series),
        tables,
    )?;
    let complete = series.iter().all(|(_, complete)| *complete);
    let series = series.into_iter().flat_map(|(ranked, _)| ranked.rows);
    let series: Vec<_> = series.map(|row| (row.start, row.stat)).collect();
    let mut whole = UsageStat::default();
    for (_, stat) in &series {
        whole.merge(stat);
    }
    Ok(Dashboard {
        agent,
        interval,
        step,
        whole,
        before: one(before.0.rows),
        series,
        tables,
        complete,
    })
}

async fn walk(host: &Host, of: Walk) -> Result<Calls, Error> {
    let answer = host
        .query(harness_contract::ask::UsageCalls {
            agent: of.agent,
            from: of.interval.from,
            to: of.interval.to,
            facet: None,
            page: harness_contract::PageRequest::resume(of.after.clone(), CALLS_WALKED),
        })
        .await?;
    Ok(Calls {
        of,
        records: answer.records.items,
        next: answer.records.next,
    })
}

async fn between(host: &Host, agent: u64, interval: Interval) -> Result<Vec<UsageRecord>, Error> {
    let (mut records, mut after) = (Vec::new(), None);
    loop {
        let of = Walk {
            agent,
            interval,
            after,
        };
        let read = walk(host, of).await?;
        records.extend(read.records);
        match read.next {
            None => return Ok(records),
            next => after = next,
        }
    }
}

async fn follow(host: Host, once: Host, of: Walk, held: Option<Calls>) -> Result<Calls, Error> {
    let mut calls = match held {
        Some(calls) => calls,
        None => walk(&once, of).await?,
    };
    let Walk {
        agent, interval, ..
    } = calls.of;
    let grows_from = calls.grows_from();
    let unended: BTreeSet<u64> = (calls.records.iter())
        .filter(|record| !record.is_final())
        .map(|record| record.time)
        .filter(|time| grows_from.is_none_or(|from| *time < from))
        .collect();
    let unended = unended.into_iter().map(|time| Interval {
        from: time,
        to: time + 1,
    });
    let since = grows_from.map(|from| Interval {
        from,
        to: interval.to,
    });
    let read = (unended.chain(since)).map(|part| between(&host, agent, part));
    let read = futures::future::try_join_all(read).await?;
    calls.read(read.into_iter().flatten().collect());
    Ok(calls)
}

impl State {
    /// The tab the view opens an agent on, or the one it was left on.
    pub(crate) fn worn(&mut self, look: Look) {
        self.tab = match self.agent {
            Some(_) => look.tab(self.tab),
            None => look.first_tab(),
        };
    }

    fn follow(&mut self, agent: Option<u64>, recorded: bool, first: Tab, cx: &mut Context<Self>) {
        let changed = agent.is_some() && self.agent != agent;
        if changed {
            *self = State {
                agent,
                tab: first,
                tip: self.tip,
                ..State::default()
            };
            cx.notify();
        }
        let followed = agent.filter(|_| recorded);
        if self.followed == followed {
            return;
        }
        self.followed = followed;
        if followed.is_none() {
            self.count.rest();
            self.data.rest();
            self.calls.rest();
            return;
        }
        self.read(cx);
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        if self.interval.is_none()
            && let Some(interval) = ending(self.span, self.tip)
        {
            self.select(interval, None);
            cx.notify();
        }
        self.read_count(cx);
        match self.draws_metrics() {
            true => self.read_dashboard(cx),
            false => self.data.rest(),
        }
        match self.tab {
            Tab::Calls => self.read_calls(cx),
            Tab::Metrics | Tab::Conversations | Tab::Setup | Tab::Record => self.calls.rest(),
        }
    }

    pub(crate) fn ticked(&mut self, tip: u64, cx: &mut Context<Self>) {
        self.tip = tip;
        let waits_for_a_head = self.followed.is_some() && self.interval.is_none();
        if waits_for_a_head {
            self.read(cx);
        }
    }

    fn draws_metrics(&self) -> bool {
        self.followed.is_some() && self.tab == Tab::Metrics
    }

    fn asked(&self) -> Option<(u64, Interval)> {
        Some((self.followed?, self.interval?))
    }

    fn read_count(&mut self, cx: &mut Context<Self>) {
        let Some((agent, interval)) = self.asked() else {
            return;
        };
        cx.reread(
            self,
            |usage| &mut usage.count,
            move |usage, reading| count(reading.host(), agent, interval, usage.tip),
            Self::read_count,
        );
    }

    fn read_dashboard(&mut self, cx: &mut Context<Self>) {
        let Some((agent, interval)) = self.asked() else {
            return;
        };
        let shown = self.shown.clone();
        cx.reread_then(
            self,
            |usage| &mut usage.data,
            move |usage, reading| load(reading.host(), agent, interval, usage.tip, shown),
            Self::read_dashboard,
            Self::dashboard_landed,
        );
    }

    fn dashboard_landed(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.refreshes) {
            return;
        }
        let is_read = self.data.ready().is_some() & self.data.refused().is_none();
        if is_read {
            self.answers.give(REFRESH, cx);
        }
        cx.notify();
    }

    fn read_calls(&mut self, cx: &mut Context<Self>) {
        let Some((agent, interval)) = self.asked() else {
            return;
        };
        let of = Walk {
            agent,
            interval: (self.filter.as_ref()).map_or(interval, |filter| filter.interval),
            after: self.walked.last().cloned().flatten(),
        };
        let once = cx.host();
        cx.reread(
            self,
            |usage| &mut usage.calls,
            move |usage, reading| {
                let held = usage.calls.ready().filter(|calls| calls.of == of);
                let held = held.cloned();
                follow(reading.host(), once, of, held)
            },
            Self::read_calls,
        );
    }

    fn show(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        self.read(cx);
        cx.notify();
    }

    fn over(&mut self, span: Span, cx: &mut Context<Self>) {
        self.span = span;
        if let Some(interval) = ending(span, self.tip) {
            self.select(interval, None);
            self.read(cx);
        }
        cx.notify();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let parse = |text: String| {
            NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
                .ok()
                .and_then(millis)
        };
        let interval = parse(self.from.text())
            .zip(parse(self.to.text()))
            .filter(|(from, to)| from < to);
        match interval {
            Some((from, to)) => {
                self.select(Interval { from, to }, None);
                self.read(cx);
            }
            None => self.problem = Some(say!(use_yyyy_mm_dd_dates).into()),
        }
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(interval) = ending(self.span, self.tip) {
            self.select(interval, self.filter.clone());
        }
        self.refreshes = self.asked().is_some();
        self.read(cx);
        cx.notify();
    }

    fn more(&mut self, table: Table, cx: &mut Context<Self>) {
        let rows = self.shown(table) + TABLE_ROWS;
        self.shown.retain(|(each, _)| *each != table);
        self.shown.push((table, rows));
        self.read(cx);
        cx.notify();
    }

    fn filter(&mut self, filter: Option<Filter>, cx: &mut Context<Self>) {
        self.turns_to(self.interval, filter);
        self.walked.clear();
        self.open.clear();
        self.show(Tab::Calls, cx);
    }

    fn older(&mut self, cx: &mut Context<Self>) {
        let next = self.calls.ready().and_then(|calls| calls.next.clone());
        if let Some(next) = next {
            self.walked.push(Some(next));
            self.read_calls(cx);
        }
        cx.notify();
    }

    fn newest(&mut self, cx: &mut Context<Self>) {
        self.walked.clear();
        self.read_calls(cx);
        cx.notify();
    }

    fn reach(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(calls) = self.calls.ready() else {
            return;
        };
        if at > self.came_to(calls) {
            self.reached = Some((calls.of.clone(), at));
            cx.notify();
        }
    }

    fn fold(&mut self, event: u64, cx: &mut Context<Self>) {
        if !self.open.remove(&event) {
            self.open.insert(event);
        }
        cx.notify();
    }
}

impl Agents {
    pub(crate) fn follow_usage(&mut self, cx: &mut Context<Self>) {
        let agent = self.screen.agent();
        let recorded = agent.is_some_and(|agent| self.has_record(agent));
        let first = self.look.first_tab();
        tell(&self.usage, cx, |usage, cx| {
            usage.follow(agent, recorded, first, cx)
        });
    }

    pub(crate) fn usage_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let tab = self.look.tab(tab);
        tell(&self.usage, cx, |usage, cx| usage.show(tab, cx));
    }

    pub(crate) fn usage_span(&mut self, span: Span, cx: &mut Context<Self>) {
        tell(&self.usage, cx, |usage, cx| usage.over(span, cx));
    }

    pub(crate) fn usage_apply(&mut self, cx: &mut Context<Self>) {
        tell(&self.usage, cx, State::apply);
    }

    pub(crate) fn usage_refresh(&mut self, cx: &mut Context<Self>) {
        tell(&self.usage, cx, State::refresh);
    }

    pub(crate) fn usage_more(&mut self, table: Table, cx: &mut Context<Self>) {
        tell(&self.usage, cx, |usage, cx| usage.more(table, cx));
    }

    pub(crate) fn usage_filter(&mut self, filter: Option<Filter>, cx: &mut Context<Self>) {
        tell(&self.usage, cx, |usage, cx| usage.filter(filter, cx));
    }

    pub(crate) fn usage_older(&mut self, cx: &mut Context<Self>) {
        tell(&self.usage, cx, State::older);
    }

    pub(crate) fn usage_newest(&mut self, cx: &mut Context<Self>) {
        tell(&self.usage, cx, State::newest);
    }

    pub(crate) fn usage_reached(&mut self, at: usize, cx: &mut Context<Self>) {
        tell(&self.usage, cx, |usage, cx| usage.reach(at, cx));
    }

    pub(crate) fn usage_fold(&mut self, event: u64, cx: &mut Context<Self>) {
        tell(&self.usage, cx, |usage, cx| usage.fold(event, cx));
    }
}

#[cfg(test)]
mod tests;
