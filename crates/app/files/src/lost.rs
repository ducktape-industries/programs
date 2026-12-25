//! Head files whose object or chunk the network no longer holds, a `lost/` row a path, kept as
//! `HoldHead` finds them, answered while a file is at the path and taken off as a commit writes
//! there or as what left the path is let go (`lines.rs`).
use ::program::{BlobId, Error, ExecCtx, QueryCtx};

use crate::objects::Folders;
use crate::paths::{join, segments};
use crate::sight::Sight;
use crate::state::{HEAD, LOST};
use crate::tree::TreeEdit;
use crate::{LostFile, PageRequest, PageResponse};

pub(crate) fn record(ctx: &ExecCtx, path: &[String], file: BlobId, missing: Vec<BlobId>) {
    let path = join(path);
    let row = LostFile {
        path: path.clone(),
        file,
        missing,
    };
    LOST.put(ctx, &path, &row);
}

pub(crate) fn forget(ctx: &ExecCtx, at: &[String]) {
    let path = join(at);
    if LOST.has(ctx, &path) {
        LOST.remove(ctx, &path);
    }
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<LostFile>, Error> {
    let sight = Sight::of(ctx);
    let folders = Folders::of(ctx);
    let head = TreeEdit::over(&folders, HEAD.get(ctx)?.map(|row| row.root));
    let mut rows = LOST.range(ctx, page)?.map(|(_, row)| row);
    let mut seen = Vec::with_capacity(rows.items.len());
    for row in std::mem::take(&mut rows.items) {
        let path = segments(&row.path)?;
        let shown = head.has_a_file_at(&path)? && !sight.hides(&path)?;
        if shown {
            seen.push(row);
        }
    }
    rows.items = seen;
    Ok(rows)
}
