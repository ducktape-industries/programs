//! The agent's dashboard kept up with what blocks write: a write to an hour's usage names its
//! facet, and the sums that hold that hour are read again by name; a written record is read into
//! the newest page of calls. A table is read whole only when rows it does not hold may take a place.
use std::collections::{BTreeMap, BTreeSet};

use harness_contract::{UsageFacet, UsageRecord, UsageStat, UsageStatRow, UsageSum, Written};
use view::prelude::*;

use super::{CALLS_WALKED, Calls, Dashboard, HOUR, Interval, Ranked, Tab, Table, stats};
use crate::Agents;
use crate::read::page;

/// What blocks wrote of the agent's usage, gathered until it is read: the hours by facet, and
/// the tables whose next rows may have moved up.
#[derive(Clone, Debug, Default)]
pub(crate) struct Moved {
    hours: BTreeSet<(UsageFacet, u64)>,
    tables: BTreeSet<Table>,
}

impl Moved {
    fn is_empty(&self) -> bool {
        self.hours.is_empty() && self.tables.is_empty()
    }
}

/// Where the dashboard shows a sum.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shown {
    Whole,
    Before,
    Bucket(u64),
    Row(Table, UsageFacet),
}

fn table_of(facet: &UsageFacet) -> Option<Table> {
    Some(match facet {
        UsageFacet::Whole => return None,
        UsageFacet::Model { .. } => Table::Models,
        UsageFacet::Tool { .. } => Table::Tools,
        UsageFacet::Egress { .. } => Table::Egress,
        UsageFacet::Reason { .. } => Table::Reasons,
        UsageFacet::Conversation { .. } => Table::Conversations,
    })
}

impl Interval {
    fn meets(self, hour: u64) -> bool {
        hour < self.to && hour + HOUR > self.from
    }

    fn bucket(self, step: u64, hour: u64) -> Interval {
        let first = self.from / HOUR * HOUR;
        let from = first + (hour - first) / step * step;
        let end = self.to.div_ceil(HOUR) * HOUR;
        Interval {
            from,
            to: end.min(from + step),
        }
    }
}

impl Ranked {
    // `row` in its rank among those shown, and whether rows not shown may take a place now
    pub(super) fn rank(&mut self, row: UsageStatRow, limit: u64) -> bool {
        let held = self.rows.iter().position(|held| held.facet == row.facet);
        if let Some(at) = held {
            self.rows.remove(at);
        }
        if row.stat == UsageStat::default() {
            return self.more;
        }
        let order = |row: &UsageStatRow| std::cmp::Reverse((row.stat.tokens(), row.stat.calls()));
        let rank = (order(&row), row.facet.clone());
        let at = (self.rows).partition_point(|held| (order(held), held.facet.clone()) < rank);
        let below_every_row_shown = at == self.rows.len() && self.more;
        if below_every_row_shown {
            return held.is_some();
        }
        self.rows.insert(at, row);
        if self.rows.len() as u64 > limit {
            self.rows.pop();
            self.more = true;
        }
        false
    }
}

impl Dashboard {
    fn sums(&self, hours: &BTreeSet<(UsageFacet, u64)>) -> BTreeMap<Shown, UsageSum> {
        let mut sums = BTreeMap::new();
        let mut ask = |shown: Shown, facet: &UsageFacet, over: Interval| {
            let sum = UsageSum {
                agent: self.agent,
                facet: facet.clone(),
                from: over.from,
                to: over.to,
            };
            sums.insert(shown, sum);
        };
        for (facet, hour) in hours {
            let (now, before) = (self.interval, self.interval.before());
            match table_of(facet) {
                Some(table) if now.meets(*hour) => {
                    ask(Shown::Row(table, facet.clone()), facet, now);
                }
                Some(_) => {}
                None => {
                    if before.meets(*hour) {
                        ask(Shown::Before, facet, before);
                    }
                    if now.meets(*hour) {
                        let bucket = now.bucket(self.step, *hour);
                        ask(Shown::Whole, facet, now);
                        ask(Shown::Bucket(bucket.from), facet, bucket);
                    }
                }
            }
        }
        sums
    }

    // the tables to read whole, since a row left its place to one not shown
    fn take(
        &mut self,
        shown: Shown,
        row: UsageStatRow,
        limit: impl Fn(Table) -> u64,
    ) -> Option<Table> {
        match shown {
            Shown::Whole => self.whole = row.stat,
            Shown::Before => self.before = row.stat,
            Shown::Bucket(start) => {
                self.series.retain(|(held, _)| *held != start);
                if row.stat != UsageStat::default() {
                    let at = self.series.partition_point(|(held, _)| *held < start);
                    self.series.insert(at, (start, row.stat));
                }
            }
            Shown::Row(table, _) => {
                let ranked = self.tables.iter_mut().find(|(each, _)| *each == table);
                let short = ranked.is_some_and(|(_, held)| held.rank(row, limit(table)));
                return short.then_some(table);
            }
        }
        None
    }
}

struct Read {
    sums: Vec<(Shown, UsageStatRow)>,
    tables: Vec<(Table, Ranked)>,
    complete: Option<bool>,
}

pub(crate) async fn sums(
    host: &Host,
    sums: Vec<UsageSum>,
    spreads: bool,
) -> Result<(Vec<UsageStatRow>, bool), Error> {
    let (mut rows, mut after) = (Vec::new(), None);
    loop {
        let asked = harness_contract::ask::UsageSums {
            sums: sums.clone(),
            spreads: Some(spreads),
            page: page(after),
        };
        let read = host.query(asked).await?;
        rows.extend(read.rows.items);
        match read.rows.next {
            None => return Ok((rows, read.complete)),
            next => after = next,
        }
    }
}

async fn read(
    host: Host,
    agent: u64,
    interval: Interval,
    asked: BTreeMap<Shown, UsageSum>,
    tables: Vec<(Table, u64)>,
) -> Result<Read, Error> {
    let (shown, asked): (Vec<Shown>, Vec<UsageSum>) = asked.into_iter().unzip();
    let named = async {
        Ok::<_, Error>(match asked.is_empty() {
            true => (Vec::new(), None),
            false => {
                let (rows, complete) = sums(&host, asked, true).await?;
                (rows, Some(complete))
            }
        })
    };
    let host = &host;
    let whole = tables.into_iter().map(|(table, rows)| async move {
        let (ranked, _) = stats(host, agent, interval, table.facets(), None, rows).await?;
        Ok::<_, Error>((table, ranked))
    });
    let whole = futures::future::try_join_all(whole);
    let ((rows, complete), tables) = futures::try_join!(named, whole)?;
    Ok(Read {
        sums: shown.into_iter().zip(rows).collect(),
        tables,
        complete,
    })
}

enum Again {
    Nothing,
    Page,
    Records(u64, u64),
}

impl Calls {
    // what of the page the records kept in `[first, last]` move: on the newest page they are read
    // alone; one that may sit past its last record, or on an older page, reads the page
    fn moved_by(&self, over: Interval, first: u64, last: u64) -> Again {
        let (from, to) = (first.max(over.from), last.min(over.to.saturating_sub(1)));
        let newest = match &self.after {
            Some(_) => self.records.first().map_or(to, |record| record.time),
            None => to,
        };
        if from > to.min(newest) {
            return Again::Nothing;
        }
        let past_the_last = self.next.is_some() && self.oldest.is_none_or(|oldest| from <= oldest);
        let two_pages_long = self.records.len() as u64 >= 2 * CALLS_WALKED;
        match self.after.is_some() || past_the_last || two_pages_long {
            true => Again::Page,
            false => Again::Records(from, to),
        }
    }

    fn put(&mut self, from: u64, to: u64, records: Vec<UsageRecord>) {
        self.records
            .retain(|held| held.time < from || held.time > to);
        let at = self.records.partition_point(|held| held.time > to);
        self.records.splice(at..at, records);
        self.oldest = self.records.last().map(|record| record.time);
    }
}

async fn records(
    host: Host,
    agent: u64,
    facet: Option<UsageFacet>,
    from: u64,
    to: u64,
) -> Result<Vec<UsageRecord>, Error> {
    let (mut records, mut after) = (Vec::new(), None);
    loop {
        let asked = harness_contract::ask::UsageCalls {
            agent,
            from,
            to: to + 1,
            facet: facet.clone(),
            page: page(after),
        };
        let read = host.query(asked).await?;
        records.extend(read.records.items);
        match read.records.next {
            None => return Ok(records),
            next => after = next,
        }
    }
}

impl Agents {
    pub(crate) fn usage_written(
        &mut self,
        agent: u64,
        written: &[Written],
        cx: &mut Context<Self>,
    ) {
        let usage = &mut self.usage;
        for wrote in written {
            match wrote {
                Written::Usage {
                    agent: of,
                    facet,
                    hour,
                } if *of == agent => {
                    usage.moved.hours.insert((facet.clone(), *hour));
                }
                Written::Record { agent: of, time } if *of == agent => {
                    let (first, last) = usage.recorded.unwrap_or((*time, *time));
                    usage.recorded = Some((first.min(*time), last.max(*time)));
                }
                _ => {}
            }
        }
        self.read_usage_moved(cx);
        self.read_calls_moved(cx);
    }

    pub(super) fn read_usage_moved(&mut self, cx: &mut Context<Self>) {
        let nothing_to_read_now = self.usage.reading.is_some() || self.usage.moved.is_empty();
        if nothing_to_read_now {
            return;
        }
        let held = match &*self.usage.data {
            Loadable::Ready(held) => held,
            Loadable::Loading(_) | Loadable::Reloading(..) => return,
            Loadable::Idle | Loadable::Failed(_) => return self.read_usage(cx),
        };
        let moved = std::mem::take(&mut self.usage.moved);
        let asked = held.sums(&moved.hours);
        let nothing_shown_moved = asked.is_empty() && moved.tables.is_empty();
        if nothing_shown_moved {
            return;
        }
        let (agent, interval) = (held.agent, held.interval);
        let tables = moved
            .tables
            .iter()
            .map(|table| (*table, self.usage.shown(*table)));
        let read = read(cx.host(), agent, interval, asked, tables.collect());
        self.usage.reading = Some(cx.land(read, move |view, read, cx| {
            view.usage.reading = None;
            match read {
                Ok(read) => view.usage_landed(read, cx),
                Err(refusal) => {
                    view.usage.moved.hours.extend(moved.hours);
                    view.usage.moved.tables.extend(moved.tables);
                    cx.log_refused("the agent's usage", &refusal);
                }
            }
        }));
    }

    fn usage_landed(&mut self, read: Read, cx: &mut Context<Self>) {
        let shown = self.usage.shown.clone();
        let limit = |table: Table| super::rows_of(&shown, table);
        if let Some(held) = self.usage.data.ready_mut() {
            for (at, row) in read.sums {
                let short = held.take(at, row, limit);
                self.usage.moved.tables.extend(short);
            }
            for (table, ranked) in read.tables {
                self.usage.moved.tables.remove(&table);
                held.tables.retain(|(each, _)| *each != table);
                held.tables.push((table, ranked));
            }
            held.complete = read.complete.unwrap_or(held.complete);
            cx.notify();
        }
        self.read_usage_moved(cx);
    }

    pub(super) fn read_calls_moved(&mut self, cx: &mut Context<Self>) {
        if self.usage.tab != Tab::Calls {
            self.usage.recorded = None;
            return;
        }
        if self.usage.reading_calls.is_some() {
            return;
        }
        let Some((first, last)) = self.usage.recorded else {
            return;
        };
        let held = match &*self.usage.calls {
            Loadable::Ready(held) => held,
            Loadable::Loading(_) | Loadable::Reloading(..) => return,
            Loadable::Idle | Loadable::Failed(_) => return self.read_calls(cx),
        };
        let filter = held.filter.as_ref();
        let Some(over) = filter.map(|filter| filter.interval).or(self.usage.interval) else {
            return;
        };
        let (from, to) = match held.moved_by(over, first, last) {
            Again::Records(from, to) => (from, to),
            Again::Page => return self.read_calls(cx),
            Again::Nothing => {
                self.usage.recorded = None;
                return;
            }
        };
        let facet = filter.and_then(|filter| filter.facet.clone());
        let read = records(cx.host(), held.agent, facet, from, to);
        self.usage.recorded = None;
        self.usage.reading_calls = Some(cx.land(read, move |view, read, cx| {
            view.usage.reading_calls = None;
            match read {
                Ok(records) => {
                    if let Some(held) = view.usage.calls.ready_mut() {
                        held.put(from, to, records);
                        cx.notify();
                    }
                    view.read_calls_moved(cx);
                }
                Err(refusal) => {
                    let (first, last) = view.usage.recorded.unwrap_or((from, to));
                    view.usage.recorded = Some((first.min(from), last.max(to)));
                    cx.log_refused("the agent's newest calls", &refusal);
                }
            }
        }));
    }
}
