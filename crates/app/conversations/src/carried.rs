//! Where a sealed conversation's places are read from: the last block, since its readers keep their
//! words and how far they have read by a place, and a predicted one can change as its block lands.
//! `MessageById` answers a message with no block yet, so its sender hears it is there.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};

use crate::MsgRow;
use crate::sealed::is_sealed;
use crate::state::{HEADS, Seq, Stored, stored};

pub(crate) fn read<T>(ctx: &QueryCtx, root_key: &str, read: impl FnOnce(&QueryCtx) -> T) -> T {
    match is_sealed(ctx, root_key) {
        true => read(&ctx.as_committed()),
        false => read(ctx),
    }
}

pub(crate) fn head(ctx: &QueryCtx, root_key: &str) -> Result<Option<Seq>, Error> {
    read(ctx, root_key, |ctx| HEADS.get(ctx, &root_key.to_owned()))
}

fn carried(ctx: &QueryCtx, row: &MsgRow) -> Result<Option<MsgRow>, Error> {
    let at = (row.root_key.clone(), row.seq);
    let there = stored(&ctx.as_committed(), &at)?.map(Stored::row);
    Ok(there.filter(|there| there.message_id == row.message_id))
}

fn answered_as(carried: Option<&MsgRow>, row: &mut MsgRow) {
    row.reply_count = carried.map_or(0, |carried| carried.reply_count);
    row.last_reply_seq = carried.and_then(|carried| carried.last_reply_seq);
}

pub(crate) fn listed<T>(
    ctx: &QueryCtx,
    items: Vec<T>,
    row: impl Fn(&mut T) -> &mut MsgRow,
) -> Result<Vec<T>, Error> {
    let mut sealed: BTreeMap<String, bool> = BTreeMap::new();
    let mut listed = Vec::with_capacity(items.len());
    for mut item in items {
        let row = row(&mut item);
        let root_key = row.root_key.clone();
        let is_sealed = sealed
            .entry(root_key)
            .or_insert_with_key(|of| is_sealed(ctx, of));
        if *is_sealed {
            let carried = carried(ctx, row)?;
            if carried.is_none() {
                continue;
            }
            answered_as(carried.as_ref(), row);
        }
        listed.push(item);
    }
    Ok(listed)
}

pub(crate) fn by_id(ctx: &QueryCtx, row: Option<MsgRow>) -> Result<Option<MsgRow>, Error> {
    let Some(mut row) = row else {
        return Ok(None);
    };
    if is_sealed(ctx, &row.root_key) {
        let carried = carried(ctx, &row)?;
        answered_as(carried.as_ref(), &mut row);
    }
    Ok(Some(row))
}
