//! Canonical tool execution records exist independently of eventual transcript delivery.
use super::*;
pub(crate) const KEYS: Map<(u64, String), UsageKey> =
    Map::packed("usage-tool/", "usage-tools/").brought_by("usage by tool in packs");

pub(crate) fn started(ctx: &ExecCtx, row: &ThreadRow, call: &str, name: &str) -> Result<(), Error> {
    if KEYS.has(ctx, &(row.id, call.to_owned())) {
        return Ok(());
    }
    create(ctx, row, call, name, Some(ctx.env().time))?;
    Ok(())
}

fn create(
    ctx: &ExecCtx,
    row: &ThreadRow,
    call: &str,
    name: &str,
    started: Option<u64>,
) -> Result<UsageKey, Error> {
    let key = insert(
        ctx,
        UsageRecord {
            attribution_known: true,
            agent: row.agent,
            conversation: row.id,
            event: 0,
            frame: None,
            height: ctx.env().height,
            time: ctx.env().time,
            started,
            finished: None,
            kind: UsageKind::Tool {
                id: call.to_owned(),
                name: name.to_owned(),
                failed: None,
            },
            execution: Some(call.to_owned()),
        },
    )?;
    KEYS.put(ctx, &(row.id, call.to_owned()), &key);
    Ok(key)
}

pub(crate) fn finished(
    ctx: &ExecCtx,
    row: &ThreadRow,
    call: &str,
    name: &str,
    failed: bool,
) -> Result<(), Error> {
    let key = match KEYS.get(ctx, &(row.id, call.to_owned()))? {
        Some(key) => key,
        None => create(ctx, row, call, name, None)?,
    };
    let mut record = RECORDS.get(ctx, &key)?.ok_or_else(|| {
        program::corrupt("usage-tool", &RECORDS.key(&key), "points at no execution")
    })?;
    let before = record.clone();
    record.finished = Some(ctx.env().time);
    record.kind = UsageKind::Tool {
        id: call.to_owned(),
        name: name.to_owned(),
        failed: Some(failed),
    };
    RECORDS.put(ctx, &key, &record);
    totals::ended(ctx, name, failed)?;
    stats::changed(ctx, &before, &record)
}

pub(super) fn attach(
    ctx: &ExecCtx,
    row: &ThreadRow,
    frame: &Frame,
    kind: &UsageKind,
) -> Result<bool, Error> {
    let UsageKind::Tool { id, failed, .. } = kind else {
        return Ok(false);
    };
    let Some(key) = KEYS.get(ctx, &(row.id, id.clone()))? else {
        return Ok(false);
    };
    let mut record = RECORDS.get(ctx, &key)?.ok_or_else(|| {
        program::corrupt("usage-tool", &RECORDS.key(&key), "points at no execution")
    })?;
    let before = record.clone();
    if record.frame.is_none() {
        record.frame = Some(frame.seq);
    }
    let UsageKind::Tool {
        failed: outcome, ..
    } = &mut record.kind
    else {
        return Err(program::corrupt(
            "usage-tool",
            &RECORDS.key(&key),
            "points at another record kind",
        ));
    };
    if outcome.is_none() {
        *outcome = *failed;
    }
    RECORDS.put(ctx, &key, &record);
    stats::changed(ctx, &before, &record)?;
    FRAME_KEYS.put(ctx, &(row.id, frame.seq), &key);
    Ok(true)
}

pub(super) fn indexed(ctx: &ExecCtx, row: &ThreadRow, kind: &UsageKind, key: UsageKey) {
    if let UsageKind::Tool { id, .. } = kind {
        KEYS.put(ctx, &(row.id, id.clone()), &key);
    }
}
