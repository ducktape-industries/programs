//! All there has been of each model, and where the time of its answers went, added to as a usage record
//! is saved, and of each tool, added to as a call of it ends: each number only grows, so what came of any
//! time is the difference of two reads, and nobody has to add up the hours for it.
use std::collections::BTreeMap;

use abi::open::Open;
use abi::spread::bucket_of;
use program::{Error, ExecCtx, QueryCtx};
use store::{Map, PageRequest, PageRows};

use super::{UsageKind, UsageRecord};
use crate::state::{MODEL_KEPT, PACES};
use crate::{AskedOfAModel, CallsOfATool, Paced, ToolTotal, Usage, UsagePace, UsageTotal};

const MICROSECONDS: u64 = 1_000;

pub(crate) const TOTALS: Map<String, AskedOfAModel> = Map::new("usage-total/");
/// By the model and the computer that received its answers, by the key [`halo_role::computer`] names it
/// by, in hex.
pub(crate) const PACED: Map<(String, String), Paced> = Map::new("usage-pace/");
pub(crate) const TOOLS: Map<String, CallsOfATool> = Map::new("tool-total/");

fn plus(all: Usage, more: &Usage) -> Usage {
    Usage {
        input: all.input + more.input,
        output: all.output + more.output,
        cache_read: all.cache_read + more.cache_read,
        cache_write: all.cache_write + more.cache_write,
    }
}

fn hold(spread: &mut BTreeMap<u16, u64>, each_us: u64, held: u64) {
    *spread.entry(bucket_of(each_us)).or_default() += held;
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
    let times = record.started.zip(record.finished);
    if let (UsageKind::Model { usage, .. }, Some((started, finished))) = (&record.kind, times) {
        let took_us = finished.saturating_sub(started) * MICROSECONDS;
        asked.timed += 1;
        asked.took_us += took_us;
        hold(&mut asked.took.0, took_us, 1);
        paced(ctx, record.conversation, &model, took_us, usage.output)?;
    }
    TOTALS.put(ctx, &model, &asked);
    Ok(())
}

/// The answer's pace is the conversation's until here: one answer is counted once.
fn paced(
    ctx: &ExecCtx,
    conversation: u64,
    model: &str,
    took_us: u64,
    output: u64,
) -> Result<(), Error> {
    let Some(pace) = PACES.get(ctx, &conversation)? else {
        return Ok(());
    };
    PACES.remove(ctx, &conversation);
    let Some(halo) = abi::unhex(&pace.on) else {
        return Ok(());
    };
    let listed = halo_role::listed(ctx, &halo)?;
    let beside = listed.and_then(|computer| computer.beside);
    let computer = halo_role::computer(&halo, beside);
    let of = (model.to_owned(), abi::hex(&computer));
    let written_us = pace.whole_us.saturating_sub(pace.first_us);
    let ours_us = took_us.saturating_sub(pace.whole_us);
    let mut paced = PACED.get(ctx, &of)?.unwrap_or_default();
    paced.answers += 1;
    paced.first_us += pace.first_us;
    paced.written_us += written_us;
    paced.ours_us += ours_us;
    paced.output += output;
    let spread = &mut paced.spread.0;
    hold(&mut spread.first, pace.first_us, 1);
    hold(&mut spread.ours, ours_us, 1);
    if let Some(a_token_us) = written_us.checked_div(output) {
        hold(&mut spread.token, a_token_us, output);
    }
    PACED.put(ctx, &of, &paced);
    Ok(())
}

pub(super) fn ended(ctx: &ExecCtx, tool: &str, failed: bool) -> Result<(), Error> {
    let tool = tool.to_owned();
    let mut calls = TOOLS.get(ctx, &tool)?.unwrap_or_default();
    calls.ended += 1;
    calls.failed += u64::from(failed);
    TOOLS.put(ctx, &tool, &calls);
    Ok(())
}

pub(crate) fn tools(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<ToolTotal>>, Error> {
    let tools = TOOLS.range(ctx, page)?;
    let tools = tools.map(|(tool, calls)| Open::of(&ToolTotal { tool, calls }));
    Ok(tools.into())
}

pub(crate) fn paces(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<UsagePace>>, Error> {
    let paces = PACED.range(ctx, page)?;
    let paces = paces.map(|((model, on), paced)| {
        let of = format!("{model} {on}");
        Open::of(&UsagePace { of, paced })
    });
    Ok(paces.into())
}

pub(crate) fn totals(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<UsageTotal>>, Error> {
    let totals = TOTALS.range(ctx, page)?;
    let totals = totals.map(|(model, asked)| Open::of(&UsageTotal { model, asked }));
    Ok(totals.into())
}
