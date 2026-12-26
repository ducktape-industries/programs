//! Timestamped execution evidence, independent of transcript payloads and lifetime tallies. An
//! earlier build kept each provider's window under the records' own prefix, by the provider's name:
//! those rows go before a walk reads the records whole.
pub(crate) mod egress;
pub(crate) mod hours;
pub(crate) mod stats;
pub(crate) mod tools;
use crate::{Body, Frame, PageRequest, Said, ThreadRow, Usage};
pub(crate) use harness_contract::{UsageKind, UsagePage, UsageRecord, UsageTool};

use scheduler_contract::Schedule as _;

#[cfg(test)]
mod hours_tests;
use program::{Error, ExecCtx, QueryCtx, Range};

use store::{Item, Map};

pub(crate) const RECORDS: Map<(u64, u64, u64, u64), UsageRecord> =
    Map::packed("usage/", "usages/").brought_by("usage in packs");
pub(crate) const COMPLETE: Item<bool> = Item::new("usage-complete");
pub(crate) const ENDS: Map<(u64, String), u64> = Map::new("usage-end/");
pub(crate) const STARTS: Map<(u64, String), u64> = Map::new("usage-start/");

fn kind(ctx: &QueryCtx, row: &ThreadRow, frame: &Frame) -> Result<Option<UsageKind>, Error> {
    Ok(Some(match &frame.body {
        Body::Turn {
            model, usage, said, ..
        } => UsageKind::Model {
            model: model.clone(),
            usage: *usage,
            tools: said
                .iter()
                .filter_map(|said| match said {
                    Said::ToolUse { id, name, .. } => Some(UsageTool {
                        id: id.clone(),
                        name: name.clone(),
                        server: false,
                    }),
                    Said::ServerToolUse { id, name, .. } => Some(UsageTool {
                        id: id.clone(),
                        name: name.clone(),
                        server: true,
                    }),
                    _ => None,
                })
                .collect(),
        },
        Body::Result {
            call, tool, failed, ..
        }
        | Body::Arrived {
            call, tool, failed, ..
        } => UsageKind::Tool {
            id: call.clone(),
            name: tool.clone(),
            failed: Some(*failed),
        },
        Body::Refused { call, tool, .. } => UsageKind::ToolRefusal {
            id: call.clone(),
            name: tool.clone(),
        },
        Body::Read { call, tool, .. } | Body::Receipt { call, tool } => {
            let failed = crate::state::CALLS
                .get(ctx, &(row.id, call.clone()))?
                .and_then(|row| match row.state {
                    crate::CallState::Done { failed, .. } => Some(failed),
                    _ => None,
                });
            UsageKind::Tool {
                id: call.clone(),
                name: tool.clone(),
                failed,
            }
        }
        Body::Compaction { .. } => {
            let (model, usage) = SUMMARIES
                .get(ctx, &(row.id, frame.seq))?
                .unwrap_or_default();
            UsageKind::Summary { model, usage }
        }
        _ => return Ok(None),
    }))
}

pub(crate) fn started(ctx: &ExecCtx, thread: u64, call: &str) {
    STARTS.put(ctx, &(thread, call.to_owned()), &ctx.env().time);
    ENDS.remove(ctx, &(thread, call.to_owned()));
}

fn clock(kind: &UsageKind) -> &str {
    match kind {
        UsageKind::Model { .. } | UsageKind::Retry { .. } | UsageKind::ModelFailure { .. } => "",
        UsageKind::Tool { id, .. } | UsageKind::ToolRefusal { id, .. } => id,
        UsageKind::Summary { .. } => "summary",
        UsageKind::Egress { call, .. } => call,
    }
}

fn save(
    ctx: &ExecCtx,
    row: &ThreadRow,
    frame: &Frame,
    kind: UsageKind,
    live: bool,
) -> Result<(), Error> {
    if FRAME_KEYS.has(ctx, &(row.id, frame.seq)) {
        return Ok(());
    }
    if tools::attach(ctx, row, frame, &kind)? {
        return Ok(());
    }
    let call = match &kind {
        UsageKind::Retry { .. } | UsageKind::ModelFailure { .. } => {
            PURPOSE.get(ctx, &row.id)?.unwrap_or_default()
        }
        _ => clock(&kind).to_owned(),
    };
    let timed = live && !matches!(kind, UsageKind::Tool { .. } | UsageKind::ToolRefusal { .. });
    let started = if timed {
        STARTS.get(ctx, &(row.id, call.clone()))?
    } else {
        None
    };
    let finished = if timed {
        ENDS.get(ctx, &(row.id, call.clone()))?
    } else {
        None
    };
    let execution = match &kind {
        UsageKind::Tool { id, .. } => Some(id.clone()),
        _ if timed => model_execution(ctx, row.id, &call)?,
        _ => None,
    };
    let record = UsageRecord {
        agent: row.agent,
        conversation: row.id,
        frame: Some(frame.seq),
        event: 0,
        height: frame.height,
        time: frame.time,
        started,
        finished,
        kind,
        execution,
        attribution_known: live
            || crate::state::INHERITED_THROUGH.has(ctx, &row.id)
            || frame.height > row.opened,
    };
    let kind = record.kind.clone();
    let key = insert(ctx, record)?;
    tools::indexed(ctx, row, &kind, key);
    FRAME_KEYS.put(ctx, &(row.id, frame.seq), &key);
    Ok(())
}

pub(crate) fn recorded(ctx: &ExecCtx, row: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    if inherited(ctx, row, frame)? {
        return Ok(());
    }
    if let Some(kind) = kind(ctx, row, frame)? {
        save(ctx, row, frame, kind, true)?;
    }
    Ok(())
}

// a time that has not come holds nothing, which reads as if nobody had used anything; the clock of
// whoever asks may run a little ahead of the block's
pub(crate) fn begun(ctx: &QueryCtx, from: u64) -> Result<(), Error> {
    let now = ctx.env().time;
    if from < now.saturating_add(stats::HOUR) {
        return Ok(());
    }
    let today = now / stats::DAY * stats::DAY;
    let utc = crate::clock::utc;
    Err(program::invalid(format!(
        "from {from} is {}, which has not come: it is {} now, and today in UTC is from {today} to {}",
        utc(from),
        utc(now),
        today + stats::DAY
    )))
}

pub(crate) fn read(
    ctx: &QueryCtx,
    agent: u64,
    from: u64,
    to: u64,
    page: &PageRequest,
) -> Result<UsagePage, Error> {
    if from > to {
        return Err(program::invalid("usage interval starts after its end"));
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&(agent, from, to)))?;
    let mut range = listing.scan_ahead(&RECORDS.key(&agent));
    range.start = range.start.max(RECORDS.key(&(agent, from, 0u64, 0u64)));
    range.end = Some(RECORDS.key(&(agent, to, 0u64, 0u64)));
    let records = RECORDS.scan(ctx, range)?;
    Ok(UsagePage {
        records: listing.reply(
            records
                .into_iter()
                .map(|(key, value)| (RECORDS.key(&key), value)),
        ),
        history_complete: COMPLETE.get(ctx)?.unwrap_or(false),
    })
}

pub(crate) const CURSOR: Item<Vec<u8>> = Item::new("usage-cursor");

pub(crate) async fn index(ctx: &program::Ctx, limit: u64) -> Result<(), Error> {
    if index_page(ctx, limit)? {
        let env = ctx.env();
        let next = crate::Op::IndexUsage { limit };
        ctx.schedule(env.height + 1, &env.program, &next).await?;
    }
    Ok(())
}

pub(crate) fn index_page(ctx: &program::ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(program::invalid(
            "usage indexing needs a nonzero page limit",
        ));
    }
    if COMPLETE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let page = PageRequest {
        after: CURSOR.get(ctx)?,
        limit: Some(limit),
    };
    let batch = crate::state::FRAMES.range_of(ctx, &(), &page)?;
    for ((thread, _), frame) in batch.items {
        let Some(row) = crate::state::THREADS.get(ctx, &thread)? else {
            continue;
        };
        if inherited(ctx, &row, &frame)? {
            continue;
        }
        let Some(kind) = kind(ctx, &row, &frame)? else {
            continue;
        };
        save(ctx, &row, &frame, kind, false)?;
    }
    match batch.next {
        Some(next) => {
            CURSOR.put(ctx, &next);
            Ok(true)
        }
        None => {
            COMPLETE.put(ctx, &true);
            Ok(false)
        }
    }
}

const PAST_EVERY_AGENT: u64 = 1 << 56;

pub(crate) fn windows_let_go(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u64) -> Option<Vec<u8>> {
    let mut named = Range::prefix(RECORDS.prefix());
    named.start = RECORDS.key(&PAST_EVERY_AGENT);
    moves::clear_range(ctx, named, after, limit)
}

pub(crate) fn ended(ctx: &ExecCtx, thread: u64, call: &str) {
    ENDS.put(ctx, &(thread, call.to_owned()), &ctx.env().time);
}

pub(crate) const ATTEMPTS: Map<u64, u64> = Map::new("usage-attempt/");
pub(crate) const EXECUTIONS: Map<(u64, String), String> = Map::new("usage-execution/");
pub(crate) const PURPOSE: Map<u64, String> = Map::new("usage-purpose/");

pub(crate) fn model_started(ctx: &ExecCtx, thread: u64, purpose: &str) -> Result<(), Error> {
    let attempt = ATTEMPTS.get(ctx, &thread)?.unwrap_or_default() + 1;
    ATTEMPTS.put(ctx, &thread, &attempt);
    EXECUTIONS.put(
        ctx,
        &(thread, purpose.to_owned()),
        &format!("model/{attempt}"),
    );
    PURPOSE.put(ctx, &thread, &purpose.to_owned());
    started(ctx, thread, purpose);
    Ok(())
}

pub(crate) fn model_execution(
    ctx: &QueryCtx,
    thread: u64,
    purpose: &str,
) -> Result<Option<String>, Error> {
    EXECUTIONS.get(ctx, &(thread, purpose.to_owned()))
}

pub(crate) fn model_failed(ctx: &ExecCtx, row: &ThreadRow, reason: &str) -> Result<(), Error> {
    model_outcome(
        ctx,
        row,
        UsageKind::ModelFailure {
            reason: reason.to_owned(),
        },
    )
}

pub(crate) fn model_retried(ctx: &ExecCtx, row: &ThreadRow, reason: &str) -> Result<(), Error> {
    model_outcome(
        ctx,
        row,
        UsageKind::Retry {
            reason: reason.to_owned(),
        },
    )
}

fn model_outcome(ctx: &ExecCtx, row: &ThreadRow, kind: UsageKind) -> Result<(), Error> {
    let frame = crate::state::FRAMES
        .get(ctx, &(row.id, row.frames))?
        .ok_or_else(|| program::invalid("model outcome has no transcript frame"))?;
    model_ended(ctx, row.id)?;
    save(ctx, row, &frame, kind, true)
}

type UsageKey = (u64, u64, u64, u64);
pub(crate) const FRAME_KEYS: Map<(u64, u64), UsageKey> =
    Map::packed("usage-frame/", "usage-frames/").brought_by("usage by frame in packs");
pub(crate) const EVENTS: Item<u64> = Item::new("usage-events");

pub(crate) fn insert(ctx: &ExecCtx, mut record: UsageRecord) -> Result<UsageKey, Error> {
    let event = EVENTS.get(ctx)?.unwrap_or_default() + 1;
    EVENTS.put(ctx, &event);
    record.event = event;
    let key = (record.agent, record.time, record.conversation, event);
    crate::meter::add(ctx, &record)?;
    RECORDS.put(ctx, &key, &record);
    hours::saved(ctx, &record)?;
    stats::saved(ctx, &record)?;
    Ok(key)
}

pub(crate) fn model_ended(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    if let Some(purpose) = PURPOSE.get(ctx, &thread)? {
        ended(ctx, thread, &purpose);
    }
    Ok(())
}

#[cfg(test)]
mod tests;

pub(crate) const SUMMARIES: Map<(u64, u64), (Option<String>, Option<Usage>)> =
    Map::new("usage-summary/");
pub(crate) fn summary(
    ctx: &ExecCtx,
    thread: u64,
    frame: u64,
    model: Option<String>,
    usage: Option<Usage>,
) {
    SUMMARIES.put(ctx, &(thread, frame), &(model, usage));
}

fn inherited(ctx: &QueryCtx, row: &ThreadRow, frame: &Frame) -> Result<bool, Error> {
    Ok(match crate::state::INHERITED_THROUGH.get(ctx, &row.id)? {
        Some(cut) => frame.seq <= cut,
        None => frame.height < row.opened,
    })
}
