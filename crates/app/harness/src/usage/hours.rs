//! Hourly sums of reported model tokens, by agent and model and by an agent's conversations, kept
//! as each usage record is saved and filled in from the records saved before them.
use super::{EVENTS, RECORDS, UsageKind, UsageRecord};
use crate::{PageRequest, PageResponse, Usage};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};
use scheduler_contract::Schedule as _;
use store::{Item, Map};

pub const HOUR: u64 = 3_600_000;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Summed {
    pub usage: Usage,
    pub calls: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageHour {
    pub hour: u64,
    pub agent: u64,
    pub model: String,
    pub provider: Option<String>,
    pub summed: Summed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadHour {
    pub hour: u64,
    pub conversation: u64,
    pub summed: Summed,
}

pub(crate) const BY_MODEL: Map<(u64, u64, String), Summed> = Map::new("usage-hour/");
pub(crate) const BY_THREAD: Map<(u64, u64, u64), Summed> = Map::new("usage-thread-hour/");
pub(crate) const PROVIDERS: Map<String, String> = Map::new("usage-provider/");
pub(crate) const SINCE: Item<u64> = Item::new("usage-hours-since");
pub(crate) const FILLED: Item<Vec<u8>> = Item::new("usage-hours-filled");
pub(crate) const FILL_DONE: Item<bool> = Item::new("usage-hours-done");

fn tokens(kind: &UsageKind) -> Option<(String, Usage)> {
    match kind {
        UsageKind::Model { model, usage, .. } => Some((model.clone(), *usage)),
        UsageKind::Summary {
            model,
            usage: Some(usage),
        } => Some((model.clone().unwrap_or_default(), *usage)),
        _ => None,
    }
}

fn since(ctx: &ExecCtx, first_counted: u64) -> Result<u64, Error> {
    if let Some(since) = SINCE.get(ctx)? {
        return Ok(since);
    }
    SINCE.put(ctx, &first_counted);
    Ok(first_counted)
}

fn summed(total: Summed, usage: Usage) -> Summed {
    Summed {
        usage: Usage {
            input: total.usage.input + usage.input,
            output: total.usage.output + usage.output,
            cache_read: total.usage.cache_read + usage.cache_read,
            cache_write: total.usage.cache_write + usage.cache_write,
        },
        calls: total.calls + 1,
    }
}

fn add(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    if !record.attribution_known {
        return Ok(());
    }
    let Some((model, usage)) = tokens(&record.kind) else {
        return Ok(());
    };
    let hour = record.time / HOUR * HOUR;
    let by_model = (hour, record.agent, model.clone());
    let total = BY_MODEL.get(ctx, &by_model)?.unwrap_or_default();
    BY_MODEL.put(ctx, &by_model, &summed(total, usage));
    let by_thread = (record.agent, hour, record.conversation);
    let total = BY_THREAD.get(ctx, &by_thread)?.unwrap_or_default();
    BY_THREAD.put(ctx, &by_thread, &summed(total, usage));
    let kept = crate::state::MODEL_KEPT.get(ctx, &record.conversation)?;
    let provider = kept
        .filter(|kept| kept.model == model)
        .map(|kept| kept.provider);
    if let Some(provider) = provider {
        let known = PROVIDERS.get(ctx, &model)?;
        if known.as_ref() != Some(&provider) {
            PROVIDERS.put(ctx, &model, &provider);
        }
    }
    Ok(())
}

pub(crate) fn saved(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    since(ctx, record.event)?;
    add(ctx, record)
}

pub(crate) async fn fill(ctx: &program::Ctx, limit: u64) -> Result<(), Error> {
    if fill_page(ctx, limit)? {
        let env = ctx.env();
        ctx.schedule(
            env.height + 1,
            &env.program,
            &crate::Op::FillUsageHours { limit },
        )
        .await?;
    }
    Ok(())
}

pub(crate) fn fill_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(program::invalid(
            "filling usage hours needs a nonzero page limit",
        ));
    }
    if FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let next_event = EVENTS.get(ctx)?.unwrap_or_default() + 1;
    let since = since(ctx, next_event)?;
    let page = PageRequest {
        after: FILLED.get(ctx)?,
        limit: Some(limit),
    };
    let batch = RECORDS.range(ctx, &page)?;
    for (_, record) in batch.items {
        if record.event < since {
            add(ctx, &record)?;
        }
    }
    match batch.next {
        Some(next) => {
            FILLED.put(ctx, &next);
            Ok(true)
        }
        None => {
            FILL_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

pub(crate) fn by_model(
    ctx: &QueryCtx,
    from: u64,
    to: u64,
    page: &PageRequest,
) -> Result<PageResponse<UsageHour>, Error> {
    if from > to {
        return Err(program::invalid("usage hours start after their end"));
    }
    let (first, end) = (from / HOUR * HOUR, to.div_ceil(HOUR) * HOUR);
    let listing = page.listing(ctx, PageRequest::scope_of(&(from, to)))?;
    let mut range = listing.scan_ahead(&BY_MODEL.key(&()));
    range.start = range.start.max(BY_MODEL.key(&(first, 0u64, String::new())));
    range.end = Some(BY_MODEL.key(&(end, 0u64, String::new())));
    let mut rows = Vec::new();
    for ((hour, agent, model), summed) in BY_MODEL.scan(ctx, range)? {
        let provider = PROVIDERS.get(ctx, &model)?;
        let key = BY_MODEL.key(&(hour, agent, model.clone()));
        let row = UsageHour {
            hour,
            agent,
            model,
            provider,
            summed,
        };
        rows.push((key, row));
    }
    Ok(listing.reply(rows))
}

pub(crate) fn by_thread(
    ctx: &QueryCtx,
    agent: u64,
    from: u64,
    to: u64,
    page: &PageRequest,
) -> Result<PageResponse<ThreadHour>, Error> {
    if from > to {
        return Err(program::invalid("usage hours start after their end"));
    }
    let (first, end) = (from / HOUR * HOUR, to.div_ceil(HOUR) * HOUR);
    let listing = page.listing(ctx, PageRequest::scope_of(&(agent, from, to)))?;
    let mut range = listing.scan_ahead(&BY_THREAD.key(&agent));
    range.start = range.start.max(BY_THREAD.key(&(agent, first, 0u64)));
    range.end = Some(BY_THREAD.key(&(agent, end, 0u64)));
    let rows = BY_THREAD
        .scan(ctx, range)?
        .into_iter()
        .map(|(key, summed)| {
            let (_, hour, conversation) = key;
            let row = ThreadHour {
                hour,
                conversation,
                summed,
            };
            (BY_THREAD.key(&key), row)
        });
    Ok(listing.reply(rows))
}
