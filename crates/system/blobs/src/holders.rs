//! The oldest bundle holding each blob. Looking up a blob, including one nobody has put, takes no
//! range read. Only letting go of the oldest of several holdings needs its successor.
use ::program::schema::{Table, table_at};
use ::program::{Error, ExecCtx, QueryCtx, Range, wrong_state};
use abi::BlobId;
use blob::contract::{Holding, index_blob};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Indexed;

use crate::rules::{HELD, held_key, held_prefix};

pub(crate) const HOLDERS: &[u8] = b"holder/";
pub(crate) const TABLE: Table = table_at::<Holders>(HOLDERS);
pub(crate) const WHOLE: Indexed = Indexed::new("holders-noted");

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Holders {
    oldest: Holding,
    may_have_others: bool,
}

fn key(blob: &BlobId) -> Vec<u8> {
    [HOLDERS, &abi::encode(blob)].concat()
}

pub(crate) fn oldest(ctx: &QueryCtx, blob: &BlobId) -> Result<Option<Holding>, Error> {
    Ok(ctx.record::<Holders>(key(blob))?.map(|row| row.oldest))
}

pub(crate) fn note(ctx: &ExecCtx, blob: &BlobId, holding: Holding) -> Result<(), Error> {
    let key = key(blob);
    let row = match ctx.record::<Holders>(&key)? {
        None => Holders {
            oldest: holding,
            may_have_others: false,
        },
        Some(mut row) => {
            row.may_have_others |= row.oldest.bundle != holding.bundle;
            if holding.bundle <= row.oldest.bundle {
                row.oldest = holding;
            }
            row
        }
    };
    ctx.put(key, &row);
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, blob: &BlobId, n: u64) -> Result<(), Error> {
    ctx.delete(held_key(blob, n));
    let key = key(blob);
    let Some(row) = ctx.record::<Holders>(&key)? else {
        return Ok(());
    };
    if row.oldest.bundle != n {
        return Ok(());
    }
    if row.may_have_others {
        let next = Range::prefix(held_prefix(blob)).limit(2);
        let mut left = ctx.records::<Holding>(next)?.into_iter();
        if let Some((_, oldest)) = left.next() {
            ctx.put(
                key,
                &Holders {
                    oldest,
                    may_have_others: left.next().is_some(),
                },
            );
            return Ok(());
        }
    }
    ctx.delete(key);
    Ok(())
}

pub(crate) fn walk(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let rows = Range::prefix(HELD);
    let rows = match after {
        Some(key) => rows.after(key),
        None => rows,
    };
    let page = ctx.records::<Holding>(rows.limit(limit))?;
    let full = page.len() as u64 == limit;
    let mut last = None;
    for (key, holding) in page {
        let blob = key.strip_prefix(HELD).and_then(index_blob).ok_or_else(|| {
            wrong_state("a holding names no blob: check the held table before going on")
        })?;
        note(ctx, &blob, holding)?;
        last = Some(key);
    }
    if full {
        return Ok(last);
    }
    WHOLE.begun(ctx);
    Ok(None)
}
