//! What a level holds, read and changed over both tables that keep it: `o/`, one order of folders
//! and entries, and `l/`, where earlier builds kept its folders apart from its entries. A row still in
//! `l/` stands where its move puts it, folders before entries, so a level reads the same before,
//! during and after the walk.
use ::program::kernel::Order;
use ::program::{Error, ExecCtx, QueryCtx, Range};
use store::PageRequest;

use crate::state::{ENTRIES, FOLDERS, Holder, LEVELS, ORDER};
use crate::{Child, address};

const FOLDERS_LIST: u8 = 0;
const ENTRIES_LIST: u8 = 1;

pub(crate) type Row = (Holder, Vec<u8>, Child);

fn list_of(child: &Child) -> u8 {
    match child {
        Child::Folder(_) => FOLDERS_LIST,
        Child::Entry(_) => ENTRIES_LIST,
    }
}

fn in_one_order(list: u8, position: Vec<u8>) -> Vec<u8> {
    let mut in_order = vec![list];
    in_order.extend(position);
    in_order
}

pub(crate) fn standing(
    ctx: &QueryCtx,
    held_by: Holder,
    position: Vec<u8>,
    child: Child,
) -> Vec<u8> {
    let list = list_of(&child);
    let apart = (held_by, list, position, child);
    let stands_apart = LEVELS.has(ctx, &apart);
    match stands_apart {
        true => in_one_order(list, apart.2),
        false => apart.2,
    }
}

pub(crate) fn scan(ctx: &QueryCtx, ordered: Range, apart: Range) -> Result<Vec<Row>, Error> {
    let mut rows = ORDER.scan(ctx, ordered.clone())?;
    let in_order = LEVELS.scan(ctx, apart)?.into_iter();
    let in_order = in_order
        .map(|(held_by, list, position, child)| (held_by, in_one_order(list, position), child));
    let mut left_apart: Vec<Row> = in_order
        .filter(|row| ordered.admits(&ORDER.key(row)))
        .collect();
    if left_apart.is_empty() {
        return Ok(rows);
    }
    rows.append(&mut left_apart);
    rows.sort_by_cached_key(|row| ORDER.key(row));
    if ordered.order == Order::Descending {
        rows.reverse();
    }
    if let Some(limit) = ordered.limit {
        rows.truncate(limit as usize);
    }
    Ok(rows)
}

pub(crate) fn held(ctx: &QueryCtx, held_by: &Holder) -> Result<Vec<Row>, Error> {
    scan(ctx, ORDER.prefix_of(held_by), LEVELS.prefix_of(held_by))
}

pub(crate) fn insert(ctx: &ExecCtx, row: &Row) {
    ORDER.insert(ctx, row);
}

pub(crate) fn remove(ctx: &ExecCtx, row: &Row) {
    ORDER.remove(ctx, row);
    let (held_by, position, child) = row;
    let Some((list, position)) = position.split_first() else {
        return;
    };
    let apart = (held_by.clone(), *list, position.to_vec(), child.clone());
    if LEVELS.has(ctx, &apart) {
        LEVELS.remove(ctx, &apart);
    }
}

pub(crate) fn into_one_order_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let walked = LEVELS.range(ctx, &PageRequest::first(limit))?;
    for row in walked.items {
        LEVELS.remove(ctx, &row);
        let (held_by, list, position, child) = row;
        let position = in_one_order(list, position);
        keep_position(ctx, &child, &position)?;
        ORDER.insert(ctx, &(held_by, position, child));
    }
    Ok(walked.next.is_some())
}

fn keep_position(ctx: &ExecCtx, child: &Child, position: &[u8]) -> Result<(), Error> {
    match child {
        Child::Folder(folder) => {
            if let Some(mut row) = FOLDERS.get(ctx, folder)? {
                row.position = position.to_vec();
                FOLDERS.put(ctx, folder, &row);
            }
        }
        Child::Entry(filed) => {
            let key = address::read(filed)?.key();
            if let Some(mut row) = ENTRIES.get(ctx, &key)? {
                row.position = position.to_vec();
                ENTRIES.put(ctx, &key, &row);
            }
        }
    }
    Ok(())
}
