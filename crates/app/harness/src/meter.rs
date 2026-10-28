//! Tokens each conversation spent per UTC hour, added as each usage record is saved.
use crate::{PageRequest, PageResponse, Usage, UsageKind, UsageRecord};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};
use store::Map;

const HOUR_MS: u64 = 3_600_000;

pub(crate) const HOURS: Map<(u64, u64, u64), Usage> = Map::new("meter/");

/// One conversation's tokens in one UTC hour, counted in hours since the Unix epoch.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MeterRow {
    pub hour: u64,
    pub agent: u64,
    pub conversation: u64,
    pub usage: Usage,
}

fn spent(kind: &UsageKind) -> Option<&Usage> {
    match kind {
        UsageKind::Model { usage, .. } => Some(usage),
        UsageKind::Summary { usage, .. } => usage.as_ref(),
        _ => None,
    }
}

fn sum(held: Usage, spent: &Usage) -> Usage {
    Usage {
        input: held.input + spent.input,
        output: held.output + spent.output,
        cache_read: held.cache_read + spent.cache_read,
        cache_write: held.cache_write + spent.cache_write,
    }
}

pub(crate) fn add(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    if !record.attribution_known {
        return Ok(());
    }
    let Some(spent) = spent(&record.kind) else {
        return Ok(());
    };
    let key = (record.time / HOUR_MS, record.agent, record.conversation);
    let held = HOURS.get(ctx, &key)?.unwrap_or_default();
    HOURS.put(ctx, &key, &sum(held, spent));
    Ok(())
}

pub(crate) fn read(
    ctx: &QueryCtx,
    hour: u64,
    agent: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<MeterRow>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(hour, agent)))?;
    let prefix = match agent {
        Some(agent) => HOURS.key(&(hour, agent)),
        None => HOURS.key(&hour),
    };
    let rows = HOURS.scan(ctx, listing.scan_ahead(&prefix))?;
    Ok(listing.reply(
        rows.into_iter()
            .map(|((hour, agent, conversation), usage)| {
                (
                    HOURS.key(&(hour, agent, conversation)),
                    MeterRow {
                        hour,
                        agent,
                        conversation,
                        usage,
                    },
                )
            }),
    ))
}
