//! What tables calls the things its links name, and where words are found in them: a table by its name,
//! a row by its first cell, a saved view by its name.
use program::{Error, QueryCtx, invalid};
use store::found::{FoundBy, FoundLink, Held, Inside, LinksInside, READ_THROUGH};
use store::things::Thing;
use store::{PageRequest, PageResponse};
use words::{Budget, Sought};

use crate::queries::{newest, row_name, walk};
use crate::shape::CALLED;
use crate::sheet::Sheet;
use crate::state::*;
use crate::turn::{day_asked, head, stand};
use crate::{Address, address};

pub(crate) fn table_name(table: u64, head: &Head) -> String {
    match head.name.is_empty() {
        true => format!("Table {table}"),
        false => head.name.clone(),
    }
}

/// The name of a row alone, and none where it is gone.
pub(crate) fn row_label(ctx: &QueryCtx, table: u64, row: u64) -> Result<Option<String>, Error> {
    let (Some(head), Some(kept)) = (HEADS.get(ctx, &table)?, ROWS.get(ctx, &(table, row))?) else {
        return Ok(None);
    };
    let sheet = Sheet::of(head.all_columns(), day_asked(ctx, None)?);
    let name = row_name(&head, &sheet.line(&kept.cells));
    Ok(Some(match name.is_empty() {
        true => format!("Row {row}"),
        false => name,
    }))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(address) = Address::read(path) else {
        return Ok(None);
    };
    let Some(head) = HEADS.get(ctx, &address.table())? else {
        return Ok(None);
    };
    let name = table_name(address.table(), &head);
    let within = match address {
        Address::Table(_) => return Ok(Some(name)),
        Address::Row { table, row } | Address::Cell { table, row, .. } => {
            row_label(ctx, table, row)?
        }
        Address::Dates { column, .. } => {
            let dates = head.columns.iter().find(|one| one.column == column);
            dates.map(|column| column.name.clone())
        }
        Address::View { view, .. } => {
            let saved = head.views.iter().find(|one| one.view == view);
            saved.map(|saved| saved.name.clone())
        }
    };
    Ok(within.map(|within| format!("{within} · {name}")))
}

fn listed_thing(table: u64, head: &Head) -> Thing {
    Thing::named(vec![table.to_string()], table_name(table, head)).found()
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(address) = Address::read(path) else {
        return Ok(Some(Thing::default()));
    };
    let table = address.table();
    let Some(head) = HEADS.get(ctx, &table)? else {
        return Ok(None);
    };
    let thing = listed_thing(table, &head);
    Ok(Some(match head.removed {
        Some(_) => thing.leaves_lists(),
        None => thing,
    }))
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    let tables = newest(ctx, false, page)?;
    Ok(tables.map(|(table, head)| listed_thing(table, &head)))
}

fn rows_said(rows: u64) -> String {
    match rows {
        1 => "Table · 1 row".to_owned(),
        rows => format!("Table · {rows} rows"),
    }
}

pub(crate) fn found(
    ctx: &QueryCtx,
    typed: &str,
    page: &PageRequest,
) -> Result<PageResponse<FoundLink>, Error> {
    let terms = words::search_terms(typed);
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&("links-found", &terms)))?;
    let budget = &mut Budget::of_a_page();
    CALLED.found(ctx, &wanted, &listing, budget, |table| {
        let head = head(ctx, *table)?;
        let link = FoundLink {
            address: at(ctx, &[&table.to_string()])?,
            name: table_name(*table, &head),
            beside: rows_said(stand(ctx, *table)?.rows),
            by: FoundBy::Name,
        };
        Ok((link, head.name))
    })
}

fn at(ctx: &QueryCtx, path: &[&str]) -> Result<String, Error> {
    let address = ducklink::path(&ctx.env().program, path);
    address.ok_or_else(|| invalid("this program has a name no link can hold"))
}

const TOO_MUCH: &str = "tables hold more than one look reads through, so none of their rows were read. The rows query reads one table: find it with tables, and give it the text as search";

/// The rows of every table that hold one of several texts. All of them are read or none.
pub(crate) fn inside(ctx: &QueryCtx, ask: &LinksInside) -> Result<Inside, Error> {
    let sought = Sought::of(&ask.texts).map_err(invalid)?;
    let mut inside = Inside {
        found: vec![Held::default(); ask.texts.len()],
        unread: None,
    };
    let budget = &mut Budget::of_a_page();
    let mut read = 0;
    let today = day_asked(ctx, None)?;
    let mut page = PageRequest::first(100);
    loop {
        let tables = newest(ctx, false, &page)?;
        for (table, head) in &tables.items {
            let name = table_name(*table, head);
            let sheet = Sheet::of(head.all_columns(), today);
            let mut is_too_much = false;
            walk(ctx, *table, 0, |row, kept| {
                let of_row = sheet.line(&kept.cells);
                let said: Vec<String> = (head.columns.iter())
                    .map(|column| of_row.text(column.column))
                    .collect();
                let said = said.join(" ").replace('\n', " ");
                read += said.len() as u64;
                let lines = sought.held_by(&said, budget);
                is_too_much = (read > READ_THROUGH) | budget.is_spent();
                if is_too_much {
                    return Ok(false);
                }
                for line in lines {
                    let path = [table.to_string(), address::ROW.to_owned(), row.to_string()];
                    let path: Vec<&str> = path.iter().map(String::as_str).collect();
                    let link = FoundLink {
                        address: at(ctx, &path)?,
                        name: row_name(head, &of_row),
                        beside: name.clone(),
                        by: FoundBy::Words,
                    };
                    inside.found_in(ask, line.text, link);
                }
                Ok(true)
            })?;
            if is_too_much {
                return Ok(Inside::unread(ask, TOO_MUCH.to_owned()));
            }
        }
        if tables.next.is_none() {
            return Ok(inside);
        }
        page.after = tables.next;
    }
}
