//! What a level holds, over both tables that keep it: `o/`, one order of folders and entries, and
//! `l/`, where earlier builds kept its folders apart from its entries. A child's own row in `f/` or
//! `e/` says where it sits; an `l/` row that disagrees was left by a build that could not see it, and
//! counts nowhere. One that stands is read where its move puts it: before, during and after the walk.
use ::program::kernel::Order;
use ::program::{Error, ExecCtx, QueryCtx, Range};

use crate::rules::{filed_under, holder, take_out, under};
use crate::state::{ENTRIES, FOLDERS, Holder, LEVELS, ORDER};
use crate::{Child, address};

const FOLDERS_LIST: u8 = 0;
const ENTRIES_LIST: u8 = 1;

pub(crate) type Row = (Holder, Vec<u8>, Child);
type Apart = (Holder, u8, Vec<u8>, Child);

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
    let row = (held_by, position, child);
    let apart = (row.0.clone(), list, row.1.clone(), row.2.clone());
    let stands_apart = LEVELS.has(ctx, &apart) && !ORDER.has(ctx, &row);
    match stands_apart {
        true => in_one_order(list, row.1),
        false => row.1,
    }
}

fn stands(ctx: &QueryCtx, apart: &Apart) -> Result<bool, Error> {
    let (held_by, list, position, child) = apart;
    let own_row = match child {
        Child::Folder(folder) => FOLDERS
            .get(ctx, folder)?
            .map(|row| (under(row.parent), row.position)),
        Child::Entry(filed) => ENTRIES
            .get(ctx, &address::read(filed)?.key())?
            .map(|row| (row.parent, row.position)),
    };
    let Some((parent, placed)) = own_row else {
        return Ok(false);
    };
    let named_as_it_is_read = placed == in_one_order(*list, position.clone());
    let same_position = placed == *position || named_as_it_is_read;
    let same_place = holder(&parent)? == *held_by && same_position;
    let in_order = (held_by.clone(), placed, child.clone());
    Ok(same_place && !ORDER.has(ctx, &in_order))
}

pub(crate) fn scan(ctx: &QueryCtx, ordered: Range, apart: Range) -> Result<Vec<Row>, Error> {
    let mut rows = ORDER.scan(ctx, ordered.clone())?;
    let mut left_apart = Vec::new();
    for apart in LEVELS.scan(ctx, apart)? {
        if !stands(ctx, &apart)? {
            continue;
        }
        let (held_by, list, position, child) = apart;
        let row = (held_by, in_one_order(list, position), child);
        if ordered.admits(&ORDER.key(&row)) {
            left_apart.push(row);
        }
    }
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
    let as_kept_apart = position.split_first().map(|(_, position)| position);
    for position in as_kept_apart.into_iter().chain([position.as_slice()]) {
        let apart = (
            held_by.clone(),
            list_of(child),
            position.to_vec(),
            child.clone(),
        );
        if LEVELS.has(ctx, &apart) {
            LEVELS.remove(ctx, &apart);
        }
    }
}

pub(crate) fn into_one_order_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = LEVELS.batch(ctx, after.as_deref(), limit)?;
    for (apart, ()) in walked.rows {
        let stood = stands(ctx, &apart)?;
        LEVELS.remove(ctx, &apart);
        if !stood {
            continue;
        }
        let (held_by, list, position, child) = apart;
        if let Child::Entry(filed) = &child
            && filed_under(ctx, filed)?.is_none()
        {
            take_out(ctx, filed)?;
            continue;
        }
        let position = in_one_order(list, position);
        keep_position(ctx, &child, &position)?;
        ORDER.insert(ctx, &(held_by, position, child));
    }
    Ok(walked.next)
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
