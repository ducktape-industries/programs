//! The dates in the tables, for whoever shows days: each column of dates is a list, and each row with a day
//! in it is a thing on that day, which moves there by a write of that one cell.
use abi::open::Open;
use dated_trait::{Dated, Days, HasDates, List};
use program::{AccountNumber, Error, QueryCtx, invalid};
use store::{PageRequest, PageRows};

use crate::day::{Day, DayOrder, clock};
use crate::links::table_name;
use crate::queries::{newest, row_name, walk};
use crate::sheet::Sheet;
use crate::state::*;
use crate::turn::day_asked;
use crate::{Address, Cell, Column, Kind, Op, Put, PutRow, Tables};

/// How many rows one answer looks through before it goes on in the next.
const ROWS_READ: u64 = 5_000;

/// A table that stands, and a column of dates it has.
fn found(ctx: &QueryCtx, table: u64, column: u32) -> Result<Option<(Head, Column)>, Error> {
    let head = HEADS
        .get(ctx, &table)?
        .filter(|head| head.removed.is_none());
    Ok(head.and_then(|head| {
        let column = head.columns.iter().find(|one| one.column == column)?;
        let column = column.clone();
        is_of_dates(&column).then_some((head, column))
    }))
}

fn is_of_dates(column: &Column) -> bool {
    matches!(column.kind, Kind::Date { .. })
}

fn asked(day: &str) -> Result<i32, Error> {
    let read = Day::read(day, DayOrder::DayFirst, None).filter(|day| day.at.is_none());
    let read = read.ok_or_else(|| invalid(format!("{day:?} is no day: write 2027-02-04")))?;
    Ok(read.day)
}

impl HasDates for Tables {
    fn lists(
        ctx: &QueryCtx,
        _reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<List>>, Error> {
        let tables = newest(ctx, false, &page)?;
        let lists = tables.items.iter().flat_map(|(table, head)| {
            let dates = head.columns.iter().filter(|column| is_of_dates(column));
            dates.map(|column| {
                let of = Address::Dates {
                    table: *table,
                    column: column.column,
                };
                Open::from(List {
                    path: of.path(),
                    name: format!("{} · {}", column.name, table_name(*table, head)),
                    is_somebodys: false,
                })
            })
        });
        Ok(PageRows {
            items: lists.collect(),
            next: tables.next,
        })
    }

    fn between(
        ctx: &QueryCtx,
        list: Vec<String>,
        days: Days,
        _of: Vec<AccountNumber>,
        _reader: Option<AccountNumber>,
        page: PageRequest,
    ) -> Result<PageRows<Open<Dated>>, Error> {
        let listing = page.listing(ctx, PageRequest::scope_of(&("dated", &list, &days)))?;
        let days = asked(&days.from)?..=asked(&days.to)?;
        let here = match Address::read(&list) {
            Some(Address::Dates { table, column }) => found(ctx, table, column)?.zip(Some(table)),
            _ => None,
        };
        let Some(((head, column), table)) = here else {
            return Ok(PageRows {
                items: Vec::new(),
                next: None,
            });
        };
        let after = listing.after().map(abi::decode::<u64>).transpose();
        let after = after.map_err(|_| invalid("after is the next of the page before"))?;
        let sheet = Sheet::of(head.all_columns(), day_asked(ctx, None)?);
        let mut dated = Vec::new();
        let mut read = 0;
        let mut goes_on = None;
        walk(ctx, table, after.unwrap_or_default(), |row, kept| {
            let line = sheet.line(&kept.cells);
            if let Cell::Day(day) = line.settled(column.column).as_ref()
                && days.contains(&day.day)
            {
                let of = Address::Cell {
                    table,
                    row,
                    column: column.column,
                };
                dated.push(Open::from(thing(of, *day, row, row_name(&head, &line))));
            }
            read += 1;
            let is_enough = (read == ROWS_READ) | (dated.len() as u64 >= listing.limit());
            goes_on = is_enough.then_some(row);
            Ok(!is_enough)
        })?;
        let goes_on = goes_on.map(|row| abi::encode(&row));
        Ok(PageRows {
            items: dated,
            next: listing.page(Vec::<()>::new(), goes_on).next,
        })
    }

    /// Anyone writes a cell here, so anyone moves a row to another day. A clock in it stays.
    fn moves(
        ctx: &QueryCtx,
        path: Vec<String>,
        starts: String,
        _ends: Option<String>,
        _reader: AccountNumber,
    ) -> Result<Option<Vec<u8>>, Error> {
        let Some(Address::Cell { table, row, column }) = Address::read(&path) else {
            return Ok(None);
        };
        let (Some(_), Some(kept)) = (found(ctx, table, column)?, ROWS.get(ctx, &(table, row))?)
        else {
            return Ok(None);
        };
        let head = HEADS.get(ctx, &table)?.unwrap_or_default();
        let sheet = Sheet::of(head.all_columns(), day_asked(ctx, None)?);
        let was = sheet.line(&kept.cells).settled(column).into_owned();
        let at = match was {
            Cell::Day(day) => day.at,
            _ => None,
        };
        let to = Day {
            day: asked(&starts)?,
            at,
        };
        let cell = Put {
            column: format!("#{column}"),
            to: to.to_string(),
            ..Put::default()
        };
        Ok(Some(abi::encode(&Op::Write {
            table,
            rows: vec![PutRow {
                row,
                cells: vec![cell],
            }],
            since: None,
            today: None,
            from: None,
        })))
    }
}

/// A row on its day. A clock in a cell is nobody's in particular, so it is told beside the name and the row
/// stands on that date wherever the reader is.
fn thing(of: Address, day: Day, row: u64, name: String) -> Dated {
    let name = match name.is_empty() {
        true => format!("Row {row}"),
        false => name,
    };
    let title = match day.at {
        Some(at) => format!("{name}, {}", clock(at)),
        None => name,
    };
    let on = Day { at: None, ..day };
    Dated {
        moves: true,
        ..Dated::at(of.path(), title, on.to_string(), None)
    }
}
