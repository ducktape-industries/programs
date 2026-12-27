//! The most bytes a network lets a new file hold, which the vote or the holder of files' name
//! sets: a put is asked here unless its path holds those bytes already.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, capacity};

use crate::Node;
use crate::objects::{At, file_at};
use crate::paths::join;
use crate::state::FILE_LIMIT;
use crate::tree::{Met, TreeEdit};

pub(crate) fn set(ctx: &ExecCtx, bytes: Option<u64>) -> Result<(), Error> {
    programs_contract::by_the_vote_or_the_names_holder(ctx, "limits the size of a new file")?;
    match bytes {
        Some(bytes) => FILE_LIMIT.put(ctx, &bytes),
        None => FILE_LIMIT.remove(ctx),
    }
    Ok(())
}

pub(crate) fn admit(
    ctx: &QueryCtx,
    limit: Option<u64>,
    head: &TreeEdit,
    segments: &[String],
    size: u64,
    chunks: &[BlobId],
) -> Result<(), Error> {
    let Some(most) = limit.filter(|most| size > *most) else {
        return Ok(());
    };
    if holds(ctx, head, segments, chunks)? {
        return Ok(());
    }
    Err(capacity(format!(
        "{} is {size} bytes, and a new file holds at most {most} bytes on this network (files' FileLimit): nothing was written",
        join(segments)
    )))
}

fn holds(
    ctx: &QueryCtx,
    head: &TreeEdit,
    segments: &[String],
    chunks: &[BlobId],
) -> Result<bool, Error> {
    let Some(Met::File(Node::File { file, .. })) = head.met(segments)? else {
        return Ok(false);
    };
    Ok(file_at(ctx, &file, At::Head).is_ok_and(|held| held.chunks == chunks))
}
