//! The commits read as what people and agents did here: every one but those that make, write or
//! close a personal folder, which `history/` keeps among the rest. Each is named as it lands, and
//! an upgrade walks those made before it, newest first.
use ::program::{Error, ExecCtx, QueryCtx, corrupt};

use crate::commit::ReadBy;
use crate::paths::segments;
use crate::sight::Sight;
use crate::state::{COMMITS, DIFFS, HISTORY, newest_first};
use crate::tour::ROWS_A_RUN;
use crate::{PageRequest, PageResponse, SnapshotRow};

pub(crate) fn name(ctx: &ExecCtx, seq: u64, read_by: &ReadBy) {
    match read_by {
        ReadBy::PersonalFolder(_) | ReadBy::PersonalFolderItself => {}
        ReadBy::Anyone | ReadBy::Only(_) => COMMITS.insert(ctx, &newest_first(seq)),
    }
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<SnapshotRow>, Error> {
    let sight = Sight::of(ctx);
    let seen = COMMITS.range(ctx, page)?.try_map(|at| {
        let row = HISTORY.get(ctx, &at)?.ok_or_else(|| {
            corrupt(
                "commits/",
                &at.to_be_bytes(),
                "names a commit files keeps no row of",
            )
        })?;
        Ok((!sight.hides_commit(row.seq)?).then_some(row))
    })?;
    Ok(seen.filter_map(|row| row))
}

pub(crate) fn walk(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let batch = HISTORY.batch(ctx, after.as_deref(), ROWS_A_RUN)?;
    for (at, row) in batch.rows {
        if !keeps_a_personal_folder(ctx, &row)? {
            COMMITS.insert(ctx, &at);
        }
    }
    Ok(batch.next)
}

/// A commit of a personal folder changes nothing else but the folders above it, so the deepest path
/// it changed says which one it is. One closed since is personal no more: what it held is named by
/// name ids still, and apps write settings with no message.
fn keeps_a_personal_folder(ctx: &QueryCtx, row: &SnapshotRow) -> Result<bool, Error> {
    let changed = DIFFS.get(ctx, &row.seq)?.unwrap_or_default();
    let paths = changed.iter().map(|entry| entry.path.as_str());
    let Some(deepest) = paths.max_by_key(|path| path.matches('/').count()) else {
        return Ok(false);
    };
    let path = segments(deepest)?;
    let of_a_closed_one = row.message.is_empty() && crate::sealed::was_sealed(ctx, &path)?;
    Ok(of_a_closed_one || crate::sealed::is_personal(ctx, &path)?)
}
