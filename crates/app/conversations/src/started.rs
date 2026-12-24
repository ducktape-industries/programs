//! The posts started at the top level of each place and part, newest first: what a reader meets going
//! down it, so no reply, no automatic notice and no deleted message is one.
use ::program::{Error, ExecCtx, QueryCtx, Range};
use store::Set;

use crate::MsgRow;
use crate::state::{MESSAGES, ROOTS, RootKey, newest_first};

pub const STARTED: Set<(RootKey, u64)> = Set::new("started/");

fn key(row: &MsgRow) -> (RootKey, u64) {
    (row.root_key.clone(), newest_first(row.seq))
}

pub(crate) fn noted(ctx: &ExecCtx, row: &MsgRow) {
    if row.thread.is_none() && !row.deleted && row.notice().is_none() {
        STARTED.insert(ctx, &key(row));
    }
}

pub(crate) fn forgotten(ctx: &ExecCtx, row: &MsgRow) {
    STARTED.remove(ctx, &key(row));
}

pub(crate) fn between(
    ctx: &QueryCtx,
    root_key: &str,
    (after, before): (u64, Option<u64>),
    limit: u64,
) -> Result<Vec<u64>, Error> {
    let newest = before.map_or(u64::MAX, |before| before.saturating_sub(1));
    if newest <= after {
        return Ok(Vec::new());
    }
    let at = |seq| STARTED.key(&(root_key.to_owned(), newest_first(seq)));
    let range = Range::new(at(newest), Some(at(after))).limit(limit.max(1));
    let started = STARTED.scan(ctx, range)?;
    Ok(started
        .into_iter()
        .map(|(_, tip)| newest_first(tip))
        .collect())
}

pub(crate) fn fill(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = MESSAGES.batch(ctx, after.as_deref(), limit)?;
    for (_, kept) in batch.rows {
        let row = kept.row();
        crate::spoken::noted(ctx, &row, ROOTS.has(ctx, &key(&row)))?;
        noted(ctx, &row);
    }
    Ok(batch.next)
}
