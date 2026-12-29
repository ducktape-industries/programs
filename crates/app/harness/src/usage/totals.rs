//! All there has been of each model, added to as a usage record is saved: each number only grows, so
//! what came of any time is the difference of two reads, and nobody has to add up the hours for it.
use abi::open::Open;
use program::{Error, ExecCtx, QueryCtx};
use store::{Map, PageRequest, PageRows};

use super::{UsageKind, UsageRecord};
use crate::state::MODEL_KEPT;
use crate::{AskedOfAModel, Usage, UsageTotal};

const MICROSECONDS: u64 = 1_000;

pub(crate) const TOTALS: Map<String, AskedOfAModel> = Map::new("usage-total/");

fn plus(all: Usage, more: &Usage) -> Usage {
    Usage {
        input: all.input + more.input,
        output: all.output + more.output,
        cache_read: all.cache_read + more.cache_read,
        cache_write: all.cache_write + more.cache_write,
    }
}

fn model_of(ctx: &ExecCtx, record: &UsageRecord) -> Result<Option<String>, Error> {
    match &record.kind {
        UsageKind::Model { model, .. } => Ok(Some(model.clone())),
        UsageKind::Summary { model, .. } => Ok(model.clone()),
        UsageKind::Retry { .. } | UsageKind::ModelFailure { .. } => {
            let kept = MODEL_KEPT.get(ctx, &record.conversation)?;
            Ok(kept.map(|kept| kept.model))
        }
        UsageKind::Tool { .. } | UsageKind::ToolRefusal { .. } | UsageKind::Egress { .. } => {
            Ok(None)
        }
    }
}

pub(crate) fn saved(ctx: &ExecCtx, record: &UsageRecord) -> Result<(), Error> {
    if !record.attribution_known {
        return Ok(());
    }
    let Some(model) = model_of(ctx, record)? else {
        return Ok(());
    };
    let mut asked = TOTALS.get(ctx, &model)?.unwrap_or_default();
    match &record.kind {
        UsageKind::Retry { .. } | UsageKind::ModelFailure { .. } => asked.failed += 1,
        UsageKind::Model { usage, .. } => {
            asked.answers += 1;
            asked.usage = plus(asked.usage, usage);
        }
        UsageKind::Summary { usage, .. } => {
            asked.answers += 1;
            asked.usage = plus(asked.usage, &usage.unwrap_or_default());
        }
        UsageKind::Tool { .. } | UsageKind::ToolRefusal { .. } | UsageKind::Egress { .. } => {}
    }
    let is_an_answer = matches!(record.kind, UsageKind::Model { .. });
    let times = record.started.zip(record.finished);
    if let Some((started, finished)) = times.filter(|_| is_an_answer) {
        asked.timed += 1;
        asked.took_us += finished.saturating_sub(started) * MICROSECONDS;
    }
    TOTALS.put(ctx, &model, &asked);
    Ok(())
}

pub(crate) fn totals(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<UsageTotal>>, Error> {
    let totals = TOTALS.range(ctx, page)?;
    let totals = totals.map(|(model, asked)| Open::of(&UsageTotal { model, asked }));
    Ok(totals.into())
}
