//! The one-time cleanup of the rows under `PLACES`' prefix that no forge table decodes, left there
//! by a table that no longer exists: a node lists them by raw key, and the op deletes each named
//! key that exec finds is no `PLACES` row, refusing the page on one that is.
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, wrong_state};

use crate::collect::bounded;
use crate::state::{PLACES, load_bounds};

type Keys = (Vec<Vec<u8>>, Option<Vec<u8>>);

pub(crate) fn misplaced(ctx: &QueryCtx, after: Option<&[u8]>, limit: u64) -> Result<Keys, Error> {
    let limit = bounded(ctx, limit)?;
    let mut range = Range::prefix(PLACES.prefix());
    if let Some(after) = after {
        range = range.after(after);
    }
    let entries = ctx.scan(range.limit(limit));
    let full = entries.len() as u64 == limit;
    let next = entries
        .last()
        .filter(|_| full)
        .map(|entry| entry.key.clone());
    let keys = entries
        .into_iter()
        .map(|entry| entry.key)
        .filter(|key| !a_place(ctx, key))
        .collect();
    Ok((keys, next))
}

pub(crate) fn unplace(ctx: &ExecCtx, keys: &[Vec<u8>]) -> Result<u64, Error> {
    let bound = load_bounds(ctx)?.push_walk;
    if keys.len() as u64 > bound {
        return Err(invalid(format!(
            "Misplaced deletes at most {bound} keys, not {}",
            keys.len()
        )));
    }
    for key in keys {
        if !PLACES.owns(key) {
            return Err(invalid(format!(
                "key {} is not under PLACES' prefix",
                abi::hex(key)
            )));
        }
        if a_place(ctx, key) {
            return Err(wrong_state(format!(
                "key {} is a row of PLACES: Misplaced deletes only a row no forge table decodes",
                abi::hex(key)
            )));
        }
    }
    let mut deleted = 0;
    for key in keys {
        if ctx.get(key).is_some() {
            ctx.delete(key.clone());
            deleted += 1;
        }
    }
    ctx.set_return_data(abi::encode(&deleted));
    Ok(deleted)
}

fn a_place(ctx: &QueryCtx, key: &[u8]) -> bool {
    PLACES
        .key_of(key)
        .is_ok_and(|oid| PLACES.get(ctx, &oid).is_ok())
}

#[cfg(test)]
mod tests;
