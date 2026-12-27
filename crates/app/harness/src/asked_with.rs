//! What each answer of a conversation was asked with: the parts of the request's header, which hold
//! the system prompt and the tools as the model was given them, noted by the newest frame of then
//! wherever they are not those asked with before. It stays as the frames do, open or closed.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range, invalid};
use store::Map;

use crate::state::FRAMES;
use crate::{AskedWith, Body, ThreadRow};

pub(crate) const ASKED_WITH: Map<(u64, u64), Vec<BlobId>> = Map::new("asked-with/");

const TEXT_BYTES: u64 = 32 * 1024;

type Asked = ((u64, u64), Vec<BlobId>);

fn newest(ctx: &QueryCtx, within: Range) -> Result<Option<Asked>, Error> {
    let newest = ASKED_WITH.scan(ctx, within.reverse().limit(1))?;
    Ok(newest.into_iter().next())
}

fn before(thread: u64, seq: u64) -> Range {
    let every = ASKED_WITH.prefix_of(&thread);
    Range::new(every.start, Some(ASKED_WITH.key(&(thread, seq))))
}

pub(crate) fn note(ctx: &ExecCtx, thread: &ThreadRow, parts: &[BlobId]) -> Result<(), Error> {
    let newest = newest(ctx, ASKED_WITH.prefix_of(&thread.id))?;
    let as_before = newest.is_some_and(|(_, before)| before == parts);
    match as_before {
        true => Ok(()),
        false => keep(ctx, (thread.id, thread.frames), parts),
    }
}

fn keep(ctx: &ExecCtx, at: (u64, u64), parts: &[BlobId]) -> Result<(), Error> {
    let line = ASKED_WITH.key(&at);
    ctx.blob_release_lines(line.as_slice());
    for (n, part) in (0u32..).zip(parts) {
        ctx.blob_hold_on(*part, [line.as_slice(), &n.to_be_bytes()].concat())?;
    }
    ASKED_WITH.put(ctx, &at, &parts.to_vec());
    Ok(())
}

pub(crate) fn of(
    ctx: &QueryCtx,
    thread: u64,
    seq: u64,
    offset: u64,
) -> Result<Option<AskedWith>, Error> {
    let frame = FRAMES.get(ctx, &(thread, seq))?;
    let is_an_answer = frame.is_some_and(|frame| {
        let body = frame.body;
        matches!(body, Body::Turn { .. } | Body::Compaction { .. })
    });
    if !is_an_answer {
        return Ok(None);
    }
    let Some(((_, since), parts)) = newest(ctx, before(thread, seq))? else {
        return Ok(None);
    };
    let mut size = 0;
    let mut bytes = Vec::new();
    for part in parts {
        let missing = || ctx.env().unheld("blob", part);
        let len = ctx.blob_stat(part).ok_or_else(missing)?.len;
        let from = offset.clamp(size, size + len) - size;
        let to = offset.saturating_add(TEXT_BYTES).clamp(size, size + len) - size;
        if from < to {
            let read = ctx.blob_read(part, from, to - from);
            bytes.extend(read.ok_or_else(missing)?);
        }
        size += len;
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(cut) => std::str::from_utf8(&bytes[..cut.valid_up_to()]).unwrap_or_default(),
    };
    let reaches = offset.saturating_add(text.len() as u64);
    let stands_still = text.is_empty() && offset < size;
    if stands_still {
        return Err(invalid(format!(
            "offset: {offset} is inside a character; read on from an answer's next"
        )));
    }
    Ok(Some(AskedWith {
        since,
        size,
        text: text.to_owned(),
        next: (reaches < size).then_some(reaches),
    }))
}

pub(crate) fn copied(ctx: &ExecCtx, from: u64, to: u64, through: u64) -> Result<(), Error> {
    for ((_, frames), parts) in ASKED_WITH.scan(ctx, before(from, through))? {
        keep(ctx, (to, frames), &parts)?;
    }
    Ok(())
}
