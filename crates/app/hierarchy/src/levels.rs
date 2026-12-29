//! What a level holds, over the tables that keep it: `o/`, one order of folders and entries; `w/`, the
//! rows of that order that are over; and `l/`, where earlier builds kept a level's folders apart
//! from its entries. A child's own row in `f/` or `e/` says where it sits; an `l/` row that disagrees
//! was left by a build that could not see it, and counts nowhere. One that stands is read where its move
//! puts it: before, during and after the walk.
//!
//! What is over stands apart in `w/`, so what goes on is read without passing it, and a page of a level
//! is as long as it was asked to be however much was finished there.
use ::program::kernel::Order;
use ::program::{Error, ExecCtx, QueryCtx, Range};

use crate::over::is_over;
use crate::registered::settle_ungrouped;
use crate::rules::{filed_under, holder, stored_entry, take_out, under};
use crate::state::{ENTRIES, FOLDERS, Holder, LEVELS, ORDER, PUT_AWAY};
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
    let stands_apart = LEVELS.has(ctx, &apart) && !is_in_order(ctx, &row);
    match stands_apart {
        true => in_one_order(list, row.1),
        false => row.1,
    }
}

fn is_in_order(ctx: &QueryCtx, row: &Row) -> bool {
    ORDER.has(ctx, row) || PUT_AWAY.has(ctx, row)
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
    Ok(same_place && !is_in_order(ctx, &in_order))
}

/// Every row of a stretch of the order, the ones that are over among them.
pub(crate) fn scan(ctx: &QueryCtx, ordered: Range, apart: Range) -> Result<Vec<Row>, Error> {
    let mut beside = left_apart(ctx, &ordered, apart)?;
    beside.extend(PUT_AWAY.scan(ctx, among_the_put_away(ordered.clone()))?);
    let rows = ORDER.scan(ctx, ordered.clone())?;
    Ok(merged(rows, beside, &ordered))
}

/// The rows of a stretch of the order that go on.
pub(crate) fn shown(ctx: &QueryCtx, ordered: Range, apart: Range) -> Result<Vec<Row>, Error> {
    let beside = left_apart(ctx, &ordered, apart)?;
    let rows = ORDER.scan(ctx, ordered.clone())?;
    Ok(merged(rows, beside, &ordered))
}

fn among_the_put_away(ordered: Range) -> Range {
    let there = |key: Vec<u8>| -> Vec<u8> {
        let within = key.into_iter().skip(ORDER.prefix().len());
        PUT_AWAY.prefix().bytes().chain(within).collect()
    };
    Range {
        start: there(ordered.start),
        end: ordered.end.map(there),
        ..ordered
    }
}

fn left_apart(ctx: &QueryCtx, ordered: &Range, apart: Range) -> Result<Vec<Row>, Error> {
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
    Ok(left_apart)
}

fn merged(mut rows: Vec<Row>, mut beside: Vec<Row>, ordered: &Range) -> Vec<Row> {
    if beside.is_empty() {
        return rows;
    }
    rows.append(&mut beside);
    rows.sort_by_cached_key(|row| ORDER.key(row));
    if ordered.order == Order::Descending {
        rows.reverse();
    }
    if let Some(limit) = ordered.limit {
        rows.truncate(limit as usize);
    }
    rows
}

pub(crate) fn held(ctx: &QueryCtx, held_by: &Holder) -> Result<Vec<Row>, Error> {
    scan(ctx, ORDER.prefix_of(held_by), LEVELS.prefix_of(held_by))
}

pub(crate) fn first_held(ctx: &QueryCtx, held_by: &Holder) -> Result<Option<Child>, Error> {
    let first = ORDER.prefix_of(held_by).limit(1);
    let rows = scan(ctx, first, LEVELS.prefix_of(held_by))?;
    Ok(rows.into_iter().next().map(|(_, _, child)| child))
}

/// Whether anything that goes on sits right under it.
pub(crate) fn holds_what_goes_on(ctx: &QueryCtx, held_by: &Holder) -> Result<bool, Error> {
    let first = ORDER.prefix_of(held_by).limit(1);
    Ok(!shown(ctx, first, LEVELS.prefix_of(held_by))?.is_empty())
}

pub(crate) fn insert(ctx: &ExecCtx, row: &Row) -> Result<(), Error> {
    match is_over(ctx, &row.2)? {
        true => PUT_AWAY.insert(ctx, row),
        false => ORDER.insert(ctx, row),
    }
    Ok(())
}

pub(crate) fn remove(ctx: &ExecCtx, row: &Row) {
    ORDER.remove(ctx, row);
    if PUT_AWAY.has(ctx, row) {
        PUT_AWAY.remove(ctx, row);
    }
    for apart in as_kept_apart(ctx, row) {
        LEVELS.remove(ctx, &apart);
    }
}

fn as_kept_apart(ctx: &QueryCtx, (held_by, position, child): &Row) -> Vec<Apart> {
    let without_its_list = position.split_first().map(|(_, position)| position);
    let positions = without_its_list.into_iter().chain([position.as_slice()]);
    let named = |position: &[u8]| {
        (
            held_by.clone(),
            list_of(child),
            position.to_vec(),
            child.clone(),
        )
    };
    positions
        .map(named)
        .filter(|apart| LEVELS.has(ctx, apart))
        .collect()
}

/// Puts an entry's row where it belongs once it is over or goes on again, and lists it in Ungrouped by
/// the same.
pub(crate) fn settle(ctx: &ExecCtx, key: &(String, String)) -> Result<(), Error> {
    if let Some(filed) = stored_entry(ctx, key)? {
        let child = Child::Entry(filed.address);
        let row = (holder(&filed.parent)?, filed.position, child);
        let stands = match is_over(ctx, &row.2)? {
            true => PUT_AWAY.has(ctx, &row),
            false => ORDER.has(ctx, &row) || !as_kept_apart(ctx, &row).is_empty(),
        };
        if !stands {
            remove(ctx, &row);
            keep_position(ctx, &row.2, &row.1)?;
            insert(ctx, &row)?;
        }
    }
    settle_ungrouped(ctx, key)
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
        insert(ctx, &(held_by, position, child))?;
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
