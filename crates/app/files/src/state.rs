//! Everything files keeps in its own state: the head, every snapshot it minted in commit order,
//! what each commit changed, what stands at each path now and guarded paths (files.path). Trees and
//! bytes live in blobs.
use ::program::{BlobId, Error, QueryCtx, not_found};

use crate::SnapshotRow;
use crate::objects::digest;
use crate::paths::join;

pub use files_contract::tables::*;

pub(crate) fn newest_first(seq: u64) -> u64 {
    u64::MAX - seq
}

pub(crate) fn minted(ctx: &QueryCtx, id: &BlobId) -> Result<SnapshotRow, Error> {
    let unknown = || {
        not_found(format!(
            "files minted no snapshot {}",
            abi::hex(id.digest())
        ))
    };
    let seq = SNAPSHOTS.get(ctx, &digest(id)?)?.ok_or_else(unknown)?;
    HISTORY.get(ctx, &newest_first(seq))?.ok_or_else(unknown)
}

pub(crate) fn resolve(ctx: &QueryCtx, at: Option<&BlobId>) -> Result<Option<SnapshotRow>, Error> {
    match at {
        Some(id) => minted(ctx, id).map(Some),
        None => HEAD.get(ctx),
    }
}

pub(crate) fn recorded_since(ctx: &QueryCtx, base: u64) -> Result<bool, Error> {
    Ok(RECORDED_FROM
        .get(ctx)?
        .is_some_and(|first| base + 1 >= first))
}

pub(crate) fn changed_after(
    ctx: &QueryCtx,
    segments: &[String],
    base: u64,
) -> Result<Option<(u64, usize)>, Error> {
    let after = |seq: Option<u64>| seq.filter(|seq| *seq > base);
    let changed = match segments.is_empty() {
        true => COUNT.get(ctx)?,
        false => CHANGED.get(ctx, &join(segments))?,
    };
    let mut newest = after(changed).map(|seq| (seq, segments.len()));
    for len in 1..segments.len() {
        let folder = after(TOUCHED.get(ctx, &join(&segments[..len]))?).map(|seq| (seq, len));
        newest = newest.max(folder);
    }
    Ok(newest)
}
