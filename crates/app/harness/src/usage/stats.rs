//! Usage summed per agent and UTC hour and day, overall and by model, tool, egress service,
//! failure reason and conversation, read for a range. A saved record waits (`unsummed`) to be added
//! with those after it, and a read adds the ones that wait.
use super::{COMPLETE, EVENTS, RECORDS, UsageRecord, unsummed};
pub(crate) use harness_contract::{
    AgentUsageStat, FacetName, UsageByAgent, UsageCause, UsageFacet, UsageFacets, UsageNames,
    UsageStat, UsageStatRow, UsageStats, UsageSum, cause_code, facets, named,
};

use crate::PageRequest;
use program::{Error, ExecCtx, QueryCtx, Range};

use std::collections::BTreeMap;
use store::{Budget, Item, Map};

pub const HOUR: u64 = 3_600_000;
pub const DAY: u64 = 86_400_000;
const FUEL_OF_A_ROW: u64 = 400_000;
const HOURLY: u8 = 0;
const DAILY: u8 = 1;
type StatKey = (u64, (u8, u8), u64, FacetName);

pub(crate) const STATS: Map<StatKey, UsageStat> = Map::new("usage-stat/");
pub(crate) const SINCE: Item<u64> = Item::new("usage-stats-since");
pub(crate) const FILLED: Item<Vec<u8>> = Item::new("usage-stats-filled");
pub(crate) const FILL_DONE: Item<bool> = Item::new("usage-stats-done");

fn cause_of(code: u64) -> Option<UsageCause> {
    [
        UsageCause::ModelFailure,
        UsageCause::Retry,
        UsageCause::ToolFailed,
        UsageCause::ToolRefused,
        UsageCause::RequestFailed,
    ]
    .into_iter()
    .find(|cause| cause_code(*cause) == code)
}

fn facet_of(family: u8, (id, first, second): FacetName) -> Result<UsageFacet, Error> {
    let corrupt = || program::invalid("a usage stat row names no facet");
    Ok(match family {
        0 => UsageFacet::Whole,
        1 => UsageFacet::Model {
            model: first,
            summary: id == 1,
        },
        2 => UsageFacet::Tool { name: first },
        3 => UsageFacet::Egress {
            service: first,
            method: second,
        },
        4 => UsageFacet::Reason {
            cause: cause_of(id).ok_or_else(corrupt)?,
            reason: first,
            place: second,
        },
        5 => UsageFacet::Conversation { conversation: id },
        _ => return Err(corrupt()),
    })
}

fn apply<'r>(
    ctx: &ExecCtx,
    moves: impl IntoIterator<Item = (&'r UsageRecord, bool)>,
) -> Result<(), Error> {
    let mut moves_of_each_row = BTreeMap::<StatKey, Vec<(&UsageRecord, bool)>>::new();
    for (record, plus) in moves {
        for facet in facets(record) {
            let (family, name) = named(&facet);
            for (span, width) in [(HOURLY, HOUR), (DAILY, DAY)] {
                let start = record.time / width * width;
                let key = (record.agent, (span, family.family()), start, name.clone());
                let row = moves_of_each_row.entry(key).or_default();
                row.push((record, plus));
            }
        }
    }
    for (key, moves) in moves_of_each_row {
        let stood = STATS.get(ctx, &key)?.unwrap_or_default();
        let mut stat = stood.clone();
        for (record, plus) in moves {
            stat.fold(record, plus);
        }
        if stat == stood {
            continue;
        }
        if stat.holds_nothing() {
            STATS.remove(ctx, &key);
        } else {
            STATS.put(ctx, &key, &stat);
        }
    }
    Ok(())
}

pub(crate) fn add(ctx: &ExecCtx, records: &[UsageRecord]) -> Result<(), Error> {
    apply(ctx, records.iter().map(|record| (record, true)))
}

fn since(ctx: &ExecCtx, first_counted: u64) -> Result<u64, Error> {
    if let Some(since) = SINCE.get(ctx)? {
        return Ok(since);
    }
    SINCE.put(ctx, &first_counted);
    Ok(first_counted)
}

pub(crate) fn saved(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    since(ctx, record.event)?;
    unsummed::saved(ctx, record)
}

fn counted(ctx: &ExecCtx, record: &UsageRecord) -> Result<bool, Error> {
    let Some(since) = SINCE.get(ctx)? else {
        return Ok(false);
    };
    if record.event >= since {
        return Ok(true);
    }
    if FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(true);
    }
    let key = RECORDS.key(&(record.agent, record.time, record.conversation, record.event));
    Ok(FILLED.get(ctx)?.is_some_and(|filled| key <= filled))
}

pub(crate) fn changed(ctx: &ExecCtx, old: &UsageRecord, new: &UsageRecord) -> Result<(), Error> {
    if unsummed::holds(ctx, old)? {
        return Ok(());
    }
    if !counted(ctx, old)? {
        return Ok(());
    }
    apply(ctx, [(old, false), (new, true)])
}

pub(crate) fn fill_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(program::invalid(
            "filling usage stats needs a nonzero page limit",
        ));
    }
    if FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let next_event = EVENTS.get(ctx)?.unwrap_or_default() + 1;
    let since = since(ctx, next_event)?;
    let mut range = Range::prefix(RECORDS.key(&()));
    if let Some(filled) = FILLED.get(ctx)? {
        range = range.after(filled);
    }
    let batch = RECORDS.scan(ctx, range.limit(limit))?;
    let records = batch.iter().map(|(_, record)| record);
    let older = records.filter(|record| record.event < since);
    apply(ctx, older.map(|record| (record, true)))?;
    let walked_a_whole_page = batch.len() as u64 == limit;
    match batch.last() {
        Some((key, _)) if walked_a_whole_page => {
            FILLED.put(ctx, &RECORDS.key(key));
            Ok(true)
        }
        _ => {
            FILL_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

fn scan(
    ctx: &QueryCtx,
    agent: u64,
    span: u8,
    family: u8,
    from: u64,
    to: u64,
) -> Result<Vec<(u64, UsageFacet, UsageStat)>, Error> {
    if from >= to {
        return Ok(Vec::new());
    }
    let range = Range::new(
        STATS.key(&(agent, (span, family), from)),
        Some(STATS.key(&(agent, (span, family), to))),
    );
    STATS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, (_, family), start, name), stat)| Ok((start, facet_of(family, name)?, stat)))
        .collect()
}

fn whole_hours(from: u64, to: u64) -> (u64, u64) {
    (from / HOUR * HOUR, to.div_ceil(HOUR) * HOUR)
}

fn spans(from: u64, to: u64) -> Vec<(u8, u64, u64)> {
    let (days_from, days_to) = (from.div_ceil(DAY) * DAY, to / DAY * DAY);
    if days_from < days_to {
        vec![
            (HOURLY, from, days_from),
            (DAILY, days_from, days_to),
            (HOURLY, days_to, to),
        ]
    } else {
        vec![(HOURLY, from, to)]
    }
}

fn sum(ctx: &QueryCtx, sum: &UsageSum) -> Result<UsageStat, Error> {
    let (family, name) = named(&sum.facet);
    let (first, end) = whole_hours(sum.from, sum.to);
    let has_one_row_an_hour = sum.facet == UsageFacet::Whole;
    if has_one_row_an_hour {
        let mut summed = sums(ctx, sum.agent, family.family(), first, end)?;
        return Ok(summed.remove(&UsageFacet::Whole).unwrap_or_default());
    }
    let mut summed = UsageStat::default();
    for (span, from, to) in spans(first, end) {
        let of = (sum.agent, (span, family.family()));
        let width = if span == DAILY { DAY } else { HOUR };
        let last = STATS.key(&(of.0, of.1, to));
        let mut at = from;
        while at < to {
            let next = STATS.key(&(of.0, of.1, at, name.clone()));
            let found = STATS.scan(ctx, Range::new(next, Some(last.clone())).limit(1))?;
            let Some(((_, _, start, found), stat)) = found.into_iter().next() else {
                break;
            };
            let asked = start == at && found == name;
            if asked {
                summed.merge(&stat);
            }
            at = if start > at { start } else { at + width };
        }
    }
    for record in unsummed::between(ctx, sum.agent, first, end)? {
        if facets(&record).contains(&sum.facet) {
            summed.add(&record);
        }
    }
    Ok(summed)
}

pub(crate) fn asked(
    ctx: &QueryCtx,
    sums: &[UsageSum],
    page: &PageRequest,
) -> Result<UsageStats, Error> {
    if sums.iter().any(|sum| sum.from > sum.to) {
        return Err(program::invalid("usage stats start after their end"));
    }
    for sum in sums {
        super::begun(ctx, sum.from)?;
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&sums))?;
    let rows = listing.slice(sums)?.try_map(|asked| {
        let (start, _) = whole_hours(asked.from, asked.to);
        let stat = sum(ctx, &asked)?;
        Ok(UsageStatRow {
            start,
            facet: asked.facet,
            stat,
        })
    })?;
    Ok(UsageStats {
        rows,
        complete: complete(ctx)?,
    })
}

fn sums(
    ctx: &QueryCtx,
    agent: u64,
    family: u8,
    from: u64,
    to: u64,
) -> Result<BTreeMap<UsageFacet, UsageStat>, Error> {
    summed(ctx, agent, family, (from, to), &mut Budget::of_a_page())
}

fn summed(
    ctx: &QueryCtx,
    agent: u64,
    family: u8,
    (from, to): (u64, u64),
    budget: &mut Budget,
) -> Result<BTreeMap<UsageFacet, UsageStat>, Error> {
    let mut sums = BTreeMap::<UsageFacet, UsageStat>::new();
    for (span, from, to) in spans(from, to) {
        let rows = scan(ctx, agent, span, family, from, to)?;
        budget.spend(FUEL_OF_A_ROW * rows.len() as u64);
        for (_, facet, stat) in rows {
            sums.entry(facet).or_default().merge(&stat);
        }
    }
    let unsummed = unsummed::between(ctx, agent, from, to)?;
    budget.spend(FUEL_OF_A_ROW * unsummed.len() as u64);
    for record in &unsummed {
        let of_the_family = |facet: &UsageFacet| named(facet).0.family() == family;
        for facet in facets(record).into_iter().filter(of_the_family) {
            sums.entry(facet).or_default().add(record);
        }
    }
    Ok(sums)
}

pub(crate) fn names(
    ctx: &QueryCtx,
    agent: u64,
    (from, to): (u64, u64),
    facets: UsageFacets,
    after: Option<&UsageFacet>,
    limit: Option<u64>,
) -> Result<UsageNames, Error> {
    let request = match limit {
        Some(limit) => PageRequest::first(limit),
        None => PageRequest::default(),
    };
    let listing = request.listing(ctx, Vec::new())?;
    let (first, end) = whole_hours(from, to);
    let used = sums(ctx, agent, facets.family(), first, end)?;
    let mut named: Vec<UsageFacet> = used
        .into_keys()
        .filter(|facet| after.is_none_or(|after| facet > after))
        .collect();
    let more = named.len() as u64 > listing.limit();
    named.truncate(listing.limit() as usize);
    let next = named.last().filter(|_| more).cloned();
    Ok(UsageNames {
        facets: named,
        next,
    })
}

pub(crate) fn read(
    ctx: &QueryCtx,
    agent: u64,
    from: u64,
    to: u64,
    facets: UsageFacets,
    step: Option<u64>,
    page: &PageRequest,
) -> Result<UsageStats, Error> {
    if from > to {
        return Err(program::invalid("usage stats start after their end"));
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&(agent, from, to, facets, step)))?;
    let family = facets.family();
    let (first, end) = whole_hours(from, to);
    let rows = match step {
        Some(step) => {
            let whole_hours = step >= HOUR && step % HOUR == 0;
            if !whole_hours {
                return Err(program::invalid(
                    "a usage stats step is a whole number of hours",
                ));
            }
            let buckets = (end - first).div_ceil(step);
            let start = listing.offset()? as u64;
            if start > buckets {
                return Err(program::invalid("cursor past the end of this listing"));
            }
            let asked_to = start.saturating_add(listing.limit()).min(buckets);
            let mut stop = start;
            let mut budget = Budget::of_a_page();
            let mut rows = Vec::new();
            for bucket in start..asked_to {
                if budget.is_spent() {
                    break;
                }
                stop = bucket + 1;
                let at = first.saturating_add(bucket.saturating_mul(step));
                let until = at.saturating_add(step).min(end);
                for (facet, stat) in summed(ctx, agent, family, (at, until), &mut budget)? {
                    rows.push(UsageStatRow {
                        start: at,
                        facet,
                        stat,
                    });
                }
            }
            let next = (stop < buckets).then(|| stop.to_be_bytes().to_vec());
            listing.page(rows, next)
        }
        None => {
            let mut rows: Vec<UsageStatRow> = sums(ctx, agent, family, first, end)?
                .into_iter()
                .map(|(facet, stat)| UsageStatRow {
                    start: first,
                    facet,
                    stat,
                })
                .collect();
            rows.sort_by(|a, b| {
                (b.stat.tokens(), b.stat.calls())
                    .cmp(&(a.stat.tokens(), a.stat.calls()))
                    .then_with(|| a.facet.cmp(&b.facet))
            });
            listing.slice(&rows)?
        }
    };
    Ok(UsageStats {
        rows,
        complete: complete(ctx)?,
    })
}

fn complete(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(FILL_DONE.get(ctx)?.unwrap_or(false) && COMPLETE.get(ctx)?.unwrap_or(false))
}

pub(crate) fn agent_from(ctx: &QueryCtx, first: u64) -> Result<Option<u64>, Error> {
    let mut range = Range::prefix(STATS.key(&()));
    range.start = STATS.key(&first);
    let found = STATS.scan(ctx, range.limit(1))?;
    Ok(found.into_iter().next().map(|((agent, ..), _)| agent))
}

pub(crate) fn by_agent(
    ctx: &QueryCtx,
    from: u64,
    to: u64,
    page: &PageRequest,
) -> Result<UsageByAgent, Error> {
    if from > to {
        return Err(program::invalid("usage stats start after their end"));
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&(from, to)))?;
    let (first, end) = whole_hours(from, to);
    let mut next_agent = match listing.after() {
        None => Some(0),
        Some(after) => {
            let after = <[u8; 8]>::try_from(after)
                .map_err(|_| program::invalid("a usage-by-agent cursor is an agent's number"))?;
            u64::from_be_bytes(after).checked_add(1)
        }
    };
    let (mut rows, mut walked, mut last) = (Vec::new(), 0, None);
    while walked < listing.limit() {
        let Some(at) = next_agent else {
            break;
        };
        let Some(agent) = agent_from(ctx, at)? else {
            next_agent = None;
            break;
        };
        walked += 1;
        last = Some(agent);
        next_agent = agent.checked_add(1);
        let mut sums = sums(ctx, agent, UsageFacets::Whole.family(), first, end)?;
        if let Some(stat) = sums.remove(&UsageFacet::Whole) {
            rows.push(AgentUsageStat { agent, stat });
        }
    }
    let more = match next_agent {
        Some(at) => agent_from(ctx, at)?.is_some(),
        None => false,
    };
    let next = last
        .filter(|_| more)
        .map(|agent: u64| agent.to_be_bytes().to_vec());
    Ok(UsageByAgent {
        rows: listing.page(rows, next),
        complete: complete(ctx)?,
    })
}

pub(crate) fn calls(
    ctx: &QueryCtx,
    agent: u64,
    from: u64,
    to: u64,
    facet: Option<UsageFacet>,
    page: &PageRequest,
) -> Result<super::UsagePage, Error> {
    if from > to {
        return Err(program::invalid("usage calls start after their end"));
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&(agent, from, to, &facet)))?;
    let mut range = Range::new(RECORDS.key(&(agent, from)), Some(RECORDS.key(&(agent, to))))
        .reverse()
        .limit(listing.limit());
    if let Some(after) = listing.after() {
        range.end = Some(after.to_vec());
    }
    let scanned = RECORDS.scan(ctx, range)?;
    let walked_a_whole_page = scanned.len() as u64 == listing.limit();
    let last = scanned
        .last()
        .map(|(key, _)| RECORDS.key(key))
        .filter(|_| walked_a_whole_page);
    let records = scanned
        .into_iter()
        .map(|(_, record)| record)
        .filter(|record| {
            facet
                .as_ref()
                .is_none_or(|facet| facets(record).contains(facet))
        })
        .collect();
    Ok(super::UsagePage {
        records: listing.page(records, last),
        history_complete: COMPLETE.get(ctx)?.unwrap_or(false),
    })
}

#[cfg(test)]
pub(super) mod tests;
