//! What is listed of a level, and of what is filed nowhere: each row that goes on, in its place, and in
//! the place of one that is over whatever still goes on under it, at any depth. A row that would list
//! nothing stands in neither table read here (`levels.rs`, `settle_ungrouped`), so a page is as long as
//! it was asked to be however much is over.
use ::program::{Error, Range, invalid};
use store::{PageRequest, PageResponse, PageRows};

use crate::keep::Reader;
use crate::state::{Holder, KEPT_FOLDERS, LEVELS, ORDER, OVER, UNGROUPED};
use crate::{Child, address, levels};

pub(crate) fn in_level(
    reader: &Reader<'_>,
    held_by: &Holder,
    page: &PageRequest,
) -> Result<PageResponse<Child>, Error> {
    let ctx = reader.ctx;
    let listing = page.listing(ctx, ORDER.key(held_by))?;
    listing.each_from(
        |from, most| {
            let rows = stretch(ORDER.prefix_of(held_by), from, most);
            let rows = levels::shown(ctx, rows, LEVELS.prefix_of(held_by))?.into_iter();
            Ok(rows.map(|row| (ORDER.key(&row), row.2)).collect())
        },
        |_, child, page| in_its_place(reader, child, page),
    )
}

pub(crate) fn in_ungrouped(
    reader: &Reader<'_>,
    program: &str,
    page: &PageRequest,
) -> Result<PageResponse<Child>, Error> {
    let ctx = reader.ctx;
    let program = program.to_owned();
    let listing = page.listing(ctx, UNGROUPED.key(&program))?;
    listing.each_from(
        |from, most| {
            let rows = UNGROUPED.scan(ctx, stretch(UNGROUPED.prefix_of(&program), from, most))?;
            let named = |key: (String, String)| {
                let address = address::spelled(&key.0, &key.1)
                    .ok_or_else(|| invalid(format!("{} spells no address for {}", key.0, key.1)))?;
                Ok((UNGROUPED.key(&key), Child::Entry(address)))
            };
            rows.into_iter().map(named).collect()
        },
        |_, child, page| in_its_place(reader, child, page),
    )
}

/// `whole` from a key on, and never from before it: a cursor is whatever its sender made it.
fn stretch(whole: Range, from: Option<Vec<u8>>, most: u64) -> Range {
    let start = from.unwrap_or_default().max(whole.start);
    Range { start, ..whole }.limit(most)
}

fn in_its_place(
    reader: &Reader<'_>,
    child: Child,
    page: &PageRequest,
) -> Result<PageRows<Child>, Error> {
    let is_listed = match &child {
        Child::Folder(folder) => reader.sees(KEPT_FOLDERS.get(reader.ctx, folder)?)?,
        Child::Entry(filed) => {
            let key = address::read(filed)?.key();
            if OVER.has(reader.ctx, &key) {
                let held_by_it = Holder::Entry(key.0, key.1);
                return in_level(reader, &held_by_it, page).map(PageRows::from);
            }
            true
        }
    };
    Ok(PageRows {
        items: is_listed.then_some(child).into_iter().collect(),
        next: None,
    })
}
