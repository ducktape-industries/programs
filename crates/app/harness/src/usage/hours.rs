//! Hourly sums of reported model tokens, by agent and model and by an agent's conversations, kept
//! as each usage record is saved and filled in from the records saved before them.
use super::stretches::{paged, whole_hours};
use super::{EVENTS, RECORDS, UsageKind, UsageRecord};
pub(crate) use harness_contract::{Summed, ThreadHour, UsageHour};

use crate::state::PRICES;
use crate::{ModelPrice, PageRequest, PageResponse, Usage};

use program::{Error, ExecCtx, QueryCtx, Range};

use std::collections::BTreeMap;
use store::{Budget, Item, Map, PageRows};

pub const HOUR: u64 = 3_600_000;
const FUEL_OF_A_ROW: u64 = 200_000;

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

fn summed(total: Summed, more: Summed) -> Summed {
    Summed {
        usage: Usage {
            input: total.usage.input + more.usage.input,
            output: total.usage.output + more.usage.output,
            cache_read: total.usage.cache_read + more.usage.cache_read,
            cache_write: total.usage.cache_write + more.usage.cache_write,
        },
        calls: total.calls + more.calls,
    }
}

fn add(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    if !record.attribution_known {
        return Ok(());
    }
    let Some((model, usage)) = tokens(&record.kind) else {
        return Ok(());
    };
    let once = Summed { usage, calls: 1 };
    let hour = record.time / HOUR * HOUR;
    let by_model = (hour, record.agent, model.clone());
    let total = BY_MODEL.get(ctx, &by_model)?.unwrap_or_default();
    BY_MODEL.put(ctx, &by_model, &summed(total, once));
    let by_thread = (record.agent, hour, record.conversation);
    let total = BY_THREAD.get(ctx, &by_thread)?.unwrap_or_default();
    BY_THREAD.put(ctx, &by_thread, &summed(total, once));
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
    let (first, end) = whole_hours(from, to);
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

/// Whose a sum of one stretch is, of which model, and when the price it had began.
type Told = (u64, String, Option<u64>);

fn within(
    ctx: &QueryCtx,
    (from, to): (u64, u64),
    prices: &[ModelPrice],
    providers: &mut BTreeMap<String, Option<String>>,
    budget: &mut Budget,
) -> Result<Vec<UsageHour>, Error> {
    let at = |hour: u64| BY_MODEL.key(&(hour, 0u64, String::new()));
    let hours = BY_MODEL.scan(ctx, Range::new(at(from), Some(at(to))))?;
    budget.spend(FUEL_OF_A_ROW * hours.len() as u64);
    let mut rows: BTreeMap<Told, UsageHour> = BTreeMap::new();
    for ((hour, agent, model), more) in hours {
        let provider = match providers.get(&model) {
            Some(known) => known.clone(),
            None => {
                let known = PROVIDERS.get(ctx, &model)?;
                providers.insert(model.clone(), known.clone());
                known
            }
        };
        let price = provider
            .as_deref()
            .and_then(|provider| ModelPrice::at(prices, provider, &model, hour));
        let told = (agent, model.clone(), price.map(|price| price.from));
        let row = rows.entry(told).or_insert_with(|| UsageHour {
            hour,
            agent,
            model,
            provider,
            summed: Summed::default(),
        });
        row.summed = summed(row.summed, more);
    }
    Ok(rows.into_values().collect())
}

pub(crate) fn by_stretch(
    ctx: &QueryCtx,
    from: u64,
    to: u64,
    step: u64,
    page: &PageRequest,
) -> Result<PageRows<UsageHour>, Error> {
    if from > to {
        return Err(program::invalid("usage stretches start after their end"));
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&(from, to, step)))?;
    let prices = PRICES.scan(ctx, Range::prefix(PRICES.key(&())))?;
    let prices: Vec<ModelPrice> = prices.into_iter().map(|(_, price)| price).collect();
    let mut providers = BTreeMap::new();
    let rows = paged(&listing, whole_hours(from, to), step, |stretch, budget| {
        within(ctx, stretch, &prices, &mut providers, budget)
    })?;
    Ok(rows.into())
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
    let (first, end) = whole_hours(from, to);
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
