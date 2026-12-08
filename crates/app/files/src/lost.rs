//! Head files whose object or chunk the network no longer holds, a `lost/` row a path, kept as
//! `HoldHead` finds them and taken off by the commit that next writes, moves or removes the path.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, Range};

use crate::paths::{join, segments};
use crate::sight::Sight;
use crate::state::LOST;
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

pub(crate) fn forget(ctx: &ExecCtx, at: &[String]) -> Result<(), Error> {
    let path = join(at);
    LOST.remove(ctx, &path);
    let mut beneath = LOST.key(&());
    beneath.extend_from_slice(path.as_bytes());
    beneath.push(b'/');
    for (below, _) in LOST.scan(ctx, Range::prefix(beneath))? {
        LOST.remove(ctx, &below);
    }
    Ok(())
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<LostFile>, Error> {
    let sight = Sight::of(ctx);
    let mut rows = LOST.range(ctx, page)?.map(|(_, row)| row);
    let mut seen = Vec::with_capacity(rows.items.len());
    for row in std::mem::take(&mut rows.items) {
        let hidden = sight.hides(&segments(&row.path)?)?;
        if !hidden {
            seen.push(row);
        }
    }
    rows.items = seen;
    Ok(rows)
}
