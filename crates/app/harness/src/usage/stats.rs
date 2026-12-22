//! Usage summed per agent and UTC hour and day, overall and by model, tool, egress service,
//! failure reason and conversation, kept as each record is saved or changes, read for a range.
use super::{COMPLETE, EVENTS, RECORDS, UsageKind, UsageRecord};
use crate::{PageRequest, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx, Range};
use scheduler_contract::Schedule as _;
use std::collections::BTreeMap;
use store::{Item, Map};

pub const HOUR: u64 = 3_600_000;
pub const DAY: u64 = 86_400_000;
const HOURLY: u8 = 0;
const DAILY: u8 = 1;
const EXACT_BELOW: u64 = 16;
const SLOTS_PER_DOUBLING: u64 = 8;

/// How long a kind of work took: how many were timed, their milliseconds, and how many fell in
/// each duration slot (exact under 16 ms, then eight slots for every doubling).
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Timing {
    pub count: u64,
    pub ms: u64,
    pub spread: Vec<(u16, u64)>,
}

fn slot_of(ms: u64) -> u16 {
    let shifted = ms.saturating_add(1);
    if shifted < EXACT_BELOW {
        return shifted as u16;
    }
    let doubling = u64::from(63 - shifted.leading_zeros());
    let within = (shifted >> (doubling - 3)) & (SLOTS_PER_DOUBLING - 1);
    (EXACT_BELOW + (doubling - 4) * SLOTS_PER_DOUBLING + within) as u16
}

fn middle_of(slot: u16) -> u64 {
    let slot = u64::from(slot);
    if slot < EXACT_BELOW {
        return slot.saturating_sub(1);
    }
    let past = slot - EXACT_BELOW;
    let doubling = 4 + past / SLOTS_PER_DOUBLING;
    let within = past % SLOTS_PER_DOUBLING;
    let width = 1u64 << (doubling - 3);
    let low = (SLOTS_PER_DOUBLING + within) * width;
    (low + width / 2).saturating_sub(1)
}

fn bump(field: &mut u64, by: u64, plus: bool) {
    *field = if plus {
        field.saturating_add(by)
    } else {
        field.saturating_sub(by)
    };
}

fn tally(counts: &mut Vec<(u16, u64)>, at: u16, by: u64, plus: bool) {
    match counts.binary_search_by_key(&at, |(slot, _)| *slot) {
        Ok(found) => {
            bump(&mut counts[found].1, by, plus);
            if counts[found].1 == 0 {
                counts.remove(found);
            }
        }
        Err(place) if plus => counts.insert(place, (at, by)),
        Err(_) => {}
    }
}

impl Timing {
    fn count(&mut self, ms: u64, plus: bool) {
        bump(&mut self.count, 1, plus);
        bump(&mut self.ms, ms, plus);
        tally(&mut self.spread, slot_of(ms), 1, plus);
    }

    fn merge(&mut self, other: &Timing) {
        self.count += other.count;
        self.ms += other.ms;
        for (slot, count) in &other.spread {
            tally(&mut self.spread, *slot, *count, true);
        }
    }

    pub fn quantile(&self, per_mille: u64) -> Option<u64> {
        let timed: u64 = self.spread.iter().map(|(_, count)| count).sum();
        let rank = (timed * per_mille.min(1000)).div_ceil(1000).max(1);
        let mut seen = 0;
        for (slot, count) in &self.spread {
            seen += count;
            if seen >= rank {
                return Some(middle_of(*slot));
            }
        }
        None
    }
}

/// Usage summed over some records: model responses and their tokens, summaries, tool runs,
/// refusals, retries, model failures and egress requests, each kind's outcomes and timing.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageStat {
    pub usage: Usage,
    pub responses: u64,
    pub tools_asked: u64,
    pub response_time: Timing,
    pub timed_output: u64,
    pub summaries: u64,
    pub untokened_summaries: u64,
    pub tool_runs: u64,
    pub tool_failed: u64,
    pub tool_outcome_unknown: u64,
    pub tool_refused: u64,
    pub run_time: Timing,
    pub retries: u64,
    pub model_failures: u64,
    pub requests: u64,
    pub request_failed: u64,
    pub request_outcome_unknown: u64,
    pub statuses: Vec<(u16, u64)>,
    pub request_time: Timing,
    pub unattributed: u64,
    pub last: u64,
}

impl UsageStat {
    fn spend(&mut self, usage: &Usage, plus: bool) {
        bump(&mut self.usage.input, usage.input, plus);
        bump(&mut self.usage.output, usage.output, plus);
        bump(&mut self.usage.cache_read, usage.cache_read, plus);
        bump(&mut self.usage.cache_write, usage.cache_write, plus);
    }

    fn outcome(failed: Option<bool>, failures: &mut u64, unknown: &mut u64, plus: bool) {
        match failed {
            Some(true) => bump(failures, 1, plus),
            None => bump(unknown, 1, plus),
            Some(false) => {}
        }
    }

    fn fold(&mut self, record: &UsageRecord, plus: bool) {
        if plus {
            self.last = self.last.max(record.time);
        }
        if !record.attribution_known {
            bump(&mut self.unattributed, 1, plus);
            return;
        }
        let took = record
            .started
            .zip(record.finished)
            .map(|(started, finished)| finished.saturating_sub(started));
        match &record.kind {
            UsageKind::Model { usage, tools, .. } => {
                bump(&mut self.responses, 1, plus);
                bump(&mut self.tools_asked, tools.len() as u64, plus);
                self.spend(usage, plus);
                if let Some(ms) = took {
                    self.response_time.count(ms, plus);
                    bump(&mut self.timed_output, usage.output, plus);
                }
            }
            UsageKind::Summary { usage, .. } => {
                bump(&mut self.summaries, 1, plus);
                match usage {
                    Some(usage) => self.spend(usage, plus),
                    None => bump(&mut self.untokened_summaries, 1, plus),
                }
            }
            UsageKind::Tool { failed, .. } => {
                bump(&mut self.tool_runs, 1, plus);
                Self::outcome(
                    *failed,
                    &mut self.tool_failed,
                    &mut self.tool_outcome_unknown,
                    plus,
                );
                if let Some(ms) = took {
                    self.run_time.count(ms, plus);
                }
            }
            UsageKind::ToolRefusal { .. } => bump(&mut self.tool_refused, 1, plus),
            UsageKind::Retry { .. } => bump(&mut self.retries, 1, plus),
            UsageKind::ModelFailure { .. } => bump(&mut self.model_failures, 1, plus),
            UsageKind::Egress { request, .. } => {
                bump(&mut self.requests, 1, plus);
                Self::outcome(
                    request.failed,
                    &mut self.request_failed,
                    &mut self.request_outcome_unknown,
                    plus,
                );
                if let Some(status) = request.status {
                    tally(&mut self.statuses, status, 1, plus);
                }
                self.request_time
                    .count(request.answered.saturating_sub(request.started), plus);
            }
        }
    }

    fn merge(&mut self, other: &UsageStat) {
        let summed = |mine: &mut u64, theirs: u64| *mine += theirs;
        self.spend(&other.usage, true);
        summed(&mut self.responses, other.responses);
        summed(&mut self.tools_asked, other.tools_asked);
        self.response_time.merge(&other.response_time);
        summed(&mut self.timed_output, other.timed_output);
        summed(&mut self.summaries, other.summaries);
        summed(&mut self.untokened_summaries, other.untokened_summaries);
        summed(&mut self.tool_runs, other.tool_runs);
        summed(&mut self.tool_failed, other.tool_failed);
        summed(&mut self.tool_outcome_unknown, other.tool_outcome_unknown);
        summed(&mut self.tool_refused, other.tool_refused);
        self.run_time.merge(&other.run_time);
        summed(&mut self.retries, other.retries);
        summed(&mut self.model_failures, other.model_failures);
        summed(&mut self.requests, other.requests);
        summed(&mut self.request_failed, other.request_failed);
        summed(
            &mut self.request_outcome_unknown,
            other.request_outcome_unknown,
        );
        for (status, count) in &other.statuses {
            tally(&mut self.statuses, *status, *count, true);
        }
        self.request_time.merge(&other.request_time);
        summed(&mut self.unattributed, other.unattributed);
        self.last = self.last.max(other.last);
    }

    pub fn add(&mut self, record: &UsageRecord) {
        self.fold(record, true);
    }

    fn holds_nothing(&self) -> bool {
        let empty = UsageStat {
            last: self.last,
            ..UsageStat::default()
        };
        *self == empty
    }

    pub fn tokens(&self) -> u64 {
        let usage = &self.usage;
        usage.input + usage.output + usage.cache_read + usage.cache_write
    }

    pub fn calls(&self) -> u64 {
        self.responses
            + self.summaries
            + self.tool_runs
            + self.tool_refused
            + self.retries
            + self.model_failures
            + self.requests
    }

    pub fn failures(&self) -> u64 {
        self.tool_failed + self.tool_refused + self.model_failures + self.request_failed
    }
}

/// Why a call is counted among the failures and retries.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum UsageCause {
    /// a model call that ended without an answer
    ModelFailure,
    /// a model call tried again
    Retry,
    /// a tool run that failed
    ToolFailed,
    /// a tool call refused before it ran
    ToolRefused,
    /// an egress request that failed
    RequestFailed,
}

/// What a sum is over: all of an agent's records, or those of one model, tool, egress service and
/// method, failure reason or conversation.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum UsageFacet {
    /// every record
    Whole,
    /// one model's responses, or its summaries
    Model { model: String, summary: bool },
    /// one tool's runs and refusals
    Tool { name: String },
    /// one egress service's requests by one method
    Egress { service: String, method: String },
    /// one cause and reason of failure or retry, where it happened (a tool, a service)
    Reason {
        cause: UsageCause,
        reason: String,
        place: String,
    },
    /// one conversation's records
    Conversation { conversation: u64 },
}

/// Which facets a stats read answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum UsageFacets {
    /// the sum of every record
    Whole,
    /// a sum per model
    Models,
    /// a sum per tool
    Tools,
    /// a sum per egress service and method
    Egress,
    /// a sum per failure cause, reason and place
    Reasons,
    /// a sum per conversation
    Conversations,
}

impl UsageFacet {
    pub fn of(record: &UsageRecord) -> Vec<UsageFacet> {
        facets(record)
    }

    pub fn is_in(&self, facets: UsageFacets) -> bool {
        named(self).0 == facets
    }
}

impl UsageFacets {
    fn family(self) -> u8 {
        self as u8
    }
}

/// One sum a stats read answers: its facet, the start of its time bucket (or of the range), and
/// what it sums.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageStatRow {
    pub start: u64,
    pub facet: UsageFacet,
    pub stat: UsageStat,
}

/// One sum to read: an agent's records under one facet, over the UTC hours that meet
/// `[from, to)`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageSum {
    pub agent: u64,
    pub facet: UsageFacet,
    pub from: u64,
    pub to: u64,
}

/// A page of sums, and whether every record saved before the sums began is in them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageStats {
    pub rows: crate::PageResponse<UsageStatRow>,
    pub complete: bool,
}

impl UsageStat {
    fn without_spreads(&mut self) {
        for timing in [
            &mut self.response_time,
            &mut self.run_time,
            &mut self.request_time,
        ] {
            timing.spread.clear();
        }
    }
}

impl UsageStats {
    pub(crate) fn kept(mut self, spreads: bool) -> UsageStats {
        if !spreads {
            for row in &mut self.rows.items {
                row.stat.without_spreads();
            }
        }
        self
    }
}

/// One agent's usage summed over a range.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AgentUsageStat {
    pub agent: u64,
    pub stat: UsageStat,
}

/// A page of agents' sums, and whether every record saved before the sums began is in them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageByAgent {
    pub rows: crate::PageResponse<AgentUsageStat>,
    pub complete: bool,
}

impl UsageByAgent {
    pub(crate) fn kept(mut self) -> UsageByAgent {
        for row in &mut self.rows.items {
            row.stat.without_spreads();
        }
        self
    }
}

type Named = (u64, String, String);
type StatKey = (u64, (u8, u8), u64, Named);

pub(crate) const STATS: Map<StatKey, UsageStat> = Map::new("usage-stat/");
pub(crate) const SINCE: Item<u64> = Item::new("usage-stats-since");
pub(crate) const FILLED: Item<Vec<u8>> = Item::new("usage-stats-filled");
pub(crate) const FILL_DONE: Item<bool> = Item::new("usage-stats-done");

fn cause_code(cause: UsageCause) -> u64 {
    cause as u64
}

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

fn named(facet: &UsageFacet) -> (UsageFacets, Named) {
    match facet {
        UsageFacet::Whole => (UsageFacets::Whole, (0, String::new(), String::new())),
        UsageFacet::Model { model, summary } => (
            UsageFacets::Models,
            (u64::from(*summary), model.clone(), String::new()),
        ),
        UsageFacet::Tool { name } => (UsageFacets::Tools, (0, name.clone(), String::new())),
        UsageFacet::Egress { service, method } => {
            (UsageFacets::Egress, (0, service.clone(), method.clone()))
        }
        UsageFacet::Reason {
            cause,
            reason,
            place,
        } => (
            UsageFacets::Reasons,
            (cause_code(*cause), reason.clone(), place.clone()),
        ),
        UsageFacet::Conversation { conversation } => (
            UsageFacets::Conversations,
            (*conversation, String::new(), String::new()),
        ),
    }
}

fn facet_of(family: u8, (id, first, second): Named) -> Result<UsageFacet, Error> {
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

pub(crate) fn hour_key(agent: u64, facet: &UsageFacet, hour: u64) -> Vec<u8> {
    let (family, name) = named(facet);
    STATS.key(&(agent, (HOURLY, family.family()), hour, name))
}

pub(crate) fn hours_of(agent: u64) -> Vec<u8> {
    STATS.key(&(agent, HOURLY))
}

pub(crate) fn hour_of(key: &[u8]) -> Option<(u64, UsageFacet, u64)> {
    let (agent, (span, family), hour, name) = STATS.key_of(key).ok()?;
    if span != HOURLY {
        return None;
    }
    Some((agent, facet_of(family, name).ok()?, hour))
}

pub(crate) fn facets(record: &UsageRecord) -> Vec<UsageFacet> {
    let mut facets = vec![UsageFacet::Whole];
    if !record.attribution_known {
        return facets;
    }
    facets.push(UsageFacet::Conversation {
        conversation: record.conversation,
    });
    let reason = |cause, reason: String, place: String| UsageFacet::Reason {
        cause,
        reason,
        place,
    };
    match &record.kind {
        UsageKind::Model { model, .. } => facets.push(UsageFacet::Model {
            model: model.clone(),
            summary: false,
        }),
        UsageKind::Summary { model, .. } => facets.push(UsageFacet::Model {
            model: model.clone().unwrap_or_default(),
            summary: true,
        }),
        UsageKind::Tool { name, failed, .. } => {
            facets.push(UsageFacet::Tool { name: name.clone() });
            if *failed == Some(true) {
                facets.push(reason(UsageCause::ToolFailed, String::new(), name.clone()));
            }
        }
        UsageKind::ToolRefusal { name, .. } => {
            facets.push(UsageFacet::Tool { name: name.clone() });
            facets.push(reason(UsageCause::ToolRefused, String::new(), name.clone()));
        }
        UsageKind::Retry { reason: why } => {
            facets.push(reason(UsageCause::Retry, why.clone(), String::new()))
        }
        UsageKind::ModelFailure { reason: why } => {
            facets.push(reason(UsageCause::ModelFailure, why.clone(), String::new()))
        }
        UsageKind::Egress { request, .. } => {
            facets.push(UsageFacet::Egress {
                service: request.service.clone(),
                method: request.method.clone(),
            });
            if request.failed == Some(true) {
                let status = request
                    .status
                    .map(|status| status.to_string())
                    .unwrap_or_default();
                facets.push(reason(
                    UsageCause::RequestFailed,
                    status,
                    request.service.clone(),
                ));
            }
        }
    }
    facets
}

fn apply(ctx: &ExecCtx, record: &UsageRecord, plus: bool) -> Result<(), Error> {
    for facet in facets(record) {
        let (family, name) = named(&facet);
        for (span, width) in [(HOURLY, HOUR), (DAILY, DAY)] {
            let start = record.time / width * width;
            let key = (record.agent, (span, family.family()), start, name.clone());
            let mut stat = STATS.get(ctx, &key)?.unwrap_or_default();
            stat.fold(record, plus);
            if stat.holds_nothing() {
                STATS.remove(ctx, &key);
            } else {
                STATS.put(ctx, &key, &stat);
            }
        }
    }
    Ok(())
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
    apply(ctx, record, true)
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
    if old == new {
        return Ok(());
    }
    if !counted(ctx, old)? {
        return Ok(());
    }
    apply(ctx, old, false)?;
    apply(ctx, new, true)
}

pub(crate) async fn fill(ctx: &program::Ctx, limit: u64) -> Result<(), Error> {
    if fill_page(ctx, limit)? {
        let env = ctx.env();
        ctx.schedule(
            env.height + 1,
            &env.program,
            &crate::Op::FillUsageStats { limit },
        )
        .await?;
    }
    Ok(())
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
    for (_, record) in &batch {
        if record.event < since {
            apply(ctx, record, true)?;
        }
    }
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
    let mut sums = BTreeMap::<UsageFacet, UsageStat>::new();
    for (span, from, to) in spans(from, to) {
        for (_, facet, stat) in scan(ctx, agent, span, family, from, to)? {
            sums.entry(facet).or_default().merge(&stat);
        }
    }
    Ok(sums)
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
            let stop = start.saturating_add(listing.limit()).min(buckets);
            let mut rows = Vec::new();
            for bucket in start..stop {
                let at = first.saturating_add(bucket.saturating_mul(step));
                let until = at.saturating_add(step).min(end);
                for (facet, stat) in sums(ctx, agent, family, at, until)? {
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

fn agent_from(ctx: &QueryCtx, first: u64) -> Result<Option<u64>, Error> {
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
mod tests;
