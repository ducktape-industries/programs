//! The one-time cleanup of the `OBJECTS` rows the retired on-chain mark wrote for objects it walked
//! but forge never stored: a node lists the rows it holds no place or blob for, and the op drops
//! each one exec finds unstored, refusing the page on a row still stored.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use gitcore::Oid;

use crate::collect::{bounded, oid_from};
use crate::objects::blob_id_of;
use crate::state::{OBJECTS, load_bounds, place_of};

type Rows = (Vec<Vec<u8>>, Option<Vec<u8>>);

pub(crate) fn unstored(ctx: &QueryCtx, after: Option<&[u8]>, limit: u64) -> Result<Rows, Error> {
    let limit = bounded(ctx, limit)?;
    let page = OBJECTS.batch(ctx, after, limit)?;
    let mut oids = Vec::new();
    for (bytes, ()) in page.rows {
        if stored(ctx, &bytes)?.is_none() {
            oids.push(bytes);
        }
    }
    Ok((oids, page.next))
}

pub(crate) fn forget(ctx: &ExecCtx, oids: &[Vec<u8>]) -> Result<u64, Error> {
    let bound = load_bounds(ctx)?.push_walk;
    if oids.len() as u64 > bound {
        return Err(invalid(format!(
            "Unstored drops at most {bound} rows, not {}",
            oids.len()
        )));
    }
    for bytes in oids {
        if let Some(oid) = stored(ctx, bytes)? {
            return Err(wrong_state(format!(
                "object {oid} is stored: Unstored drops only a row naming an object forge never stored"
            )));
        }
    }
    let mut dropped = 0;
    for bytes in oids {
        if OBJECTS.has(ctx, bytes) {
            OBJECTS.remove(ctx, bytes);
            dropped += 1;
        }
    }
    ctx.set_return_data(abi::encode(&dropped));
    Ok(dropped)
}

fn stored(ctx: &QueryCtx, bytes: &[u8]) -> Result<Option<Oid>, Error> {
    let Some(oid) = oid_from(bytes) else {
        return Ok(None);
    };
    let placed = place_of(ctx, &oid)?.is_some();
    let held = ctx.blob_stat(blob_id_of(&oid)).is_some();
    Ok((placed || held).then_some(oid))
}

#[cfg(test)]
mod tests;
