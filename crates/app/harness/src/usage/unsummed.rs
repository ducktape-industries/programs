//! The newest records of an agent, which no sum holds yet: they are added to its sums many at once,
//! when there are enough of them or a later hour of its begins, so an answer that ends rewrites one
//! small row and not every sum it belongs to. What reads the sums adds the records waiting here.
use super::stats::{self, HOUR};
use super::{RECORDS, UsageRecord};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx, Range};
use store::Map;

pub(crate) const SUMMED_AT_ONCE: u64 = 128;

/// The records of an agent's hour that wait: how many, and the first one's place among them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Unsummed {
    time: u64,
    conversation: u64,
    event: u64,
    records: u64,
}

type AgentHour = (u64, u64);

pub(crate) const UNSUMMED: Map<AgentHour, Unsummed> = Map::new("usage-unsummed/");

fn hour_of(record: &UsageRecord) -> AgentHour {
    (record.agent, record.time / HOUR * HOUR)
}

impl Unsummed {
    fn only(record: &UsageRecord) -> Unsummed {
        Unsummed {
            time: record.time,
            conversation: record.conversation,
            event: record.event,
            records: 1,
        }
    }

    fn holds(&self, record: &UsageRecord) -> bool {
        (record.time, record.conversation, record.event)
            >= (self.time, self.conversation, self.event)
    }

    fn to_the_end_of(&self, (agent, hour): AgentHour) -> Range {
        let first = (agent, self.time, self.conversation, self.event);
        Range::new(
            RECORDS.key(&first),
            Some(RECORDS.key(&(agent, hour + HOUR))),
        )
    }

    fn read(&self, ctx: &QueryCtx, of: AgentHour) -> Result<Vec<UsageRecord>, Error> {
        let waiting = RECORDS.scan(ctx, self.to_the_end_of(of).limit(self.records))?;
        Ok(waiting.into_iter().map(|(_, record)| record).collect())
    }

    fn sum(&self, ctx: &ExecCtx, of: AgentHour) -> Result<(), Error> {
        let records = self.read(ctx, of)?;
        UNSUMMED.remove(ctx, &of);
        stats::add(ctx, &records)
    }
}

pub(crate) fn holds(ctx: &QueryCtx, record: &UsageRecord) -> Result<bool, Error> {
    let waiting = UNSUMMED.get(ctx, &hour_of(record))?;
    Ok(waiting.is_some_and(|waiting| waiting.holds(record)))
}

pub(crate) fn saved(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    let of = hour_of(record);
    let waiting = match UNSUMMED.get(ctx, &of)? {
        Some(waiting) => waiting.holds(record).then(|| Unsummed {
            records: waiting.records + 1,
            ..waiting
        }),
        None => begun(ctx, of, record)?,
    };
    match waiting {
        None => stats::add(ctx, std::slice::from_ref(record)),
        Some(waiting) if waiting.records >= SUMMED_AT_ONCE => waiting.sum(ctx, of),
        Some(waiting) => {
            UNSUMMED.put(ctx, &of, &waiting);
            Ok(())
        }
    }
}

fn begun(ctx: &ExecCtx, of: AgentHour, record: &UsageRecord) -> Result<Option<Unsummed>, Error> {
    let only = Unsummed::only(record);
    let from_it_on = RECORDS.scan(ctx, only.to_the_end_of(of).limit(2))?;
    let stands_before_summed_ones = from_it_on.len() > 1;
    let is_the_agents_first = stats::agent_from(ctx, record.agent)? != Some(record.agent);
    if stands_before_summed_ones | is_the_agents_first {
        return Ok(None);
    }
    let earlier = Range::new(UNSUMMED.key(&of.0), Some(UNSUMMED.key(&of)));
    for (hour, waiting) in UNSUMMED.scan(ctx, earlier)? {
        waiting.sum(ctx, hour)?;
    }
    Ok(Some(only))
}

pub(crate) fn between(
    ctx: &QueryCtx,
    agent: u64,
    from: u64,
    to: u64,
) -> Result<Vec<UsageRecord>, Error> {
    if from >= to {
        return Ok(Vec::new());
    }
    let hours = Range::new(
        UNSUMMED.key(&(agent, from)),
        Some(UNSUMMED.key(&(agent, to))),
    );
    let mut records = Vec::new();
    for (of, waiting) in UNSUMMED.scan(ctx, hours)? {
        records.extend(waiting.read(ctx, of)?);
    }
    Ok(records)
}

pub(crate) fn sum_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = UNSUMMED.batch(ctx, after.as_deref(), limit)?;
    for (of, waiting) in &page.rows {
        waiting.sum(ctx, *of)?;
    }
    Ok(page.next)
}

#[cfg(test)]
mod tests;
