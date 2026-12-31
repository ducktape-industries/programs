//! Rows and their cells: adding them, writing them as somebody types, and taking them away.
use std::collections::BTreeMap;

use program::{Error, ExecCtx, QueryCtx, invalid, not_found};

use crate::people::People;
use crate::sheet::Rulebook;
use crate::state::*;
use crate::turn::{Held, Turn, day_there, put};
use crate::{Cell, Column, Kind, Landed, Note, Put, PutRow, Row, What};

fn written<'c>(head: &'c Head, named: &str) -> Result<&'c Column, Error> {
    let column = head.names().standing(named).map_err(invalid)?;
    let Kind::Calculates { formula, .. } = head.names().kind_named(&column.kind) else {
        return Ok(column);
    };
    Err(invalid(format!(
        "{} works itself out as {formula}: write the columns it reads, or give it another kind with edit_column",
        column.name
    )))
}

pub(crate) fn add(
    ctx: &ExecCtx,
    table: u64,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    today: Option<String>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let today = day_there(today.as_deref())?;
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let columns: Vec<&Column> = columns
        .iter()
        .map(|named| written(&head, named))
        .collect::<Result<_, _>>()?;
    let first = turn.stand.last_row + 1;
    if let Some((number, long)) = (first..)
        .zip(&rows)
        .find(|(_, row)| row.len() > columns.len())
    {
        return Err(invalid(format!(
            "row {} of these has {} cells and columns names {}: name a column for each, or leave the rest out",
            number - first + 1,
            long.len(),
            columns.len()
        )));
    }
    if rows.is_empty() {
        return Ok(turn.landed);
    }
    let typed = rows
        .iter()
        .flat_map(|row| columns.iter().copied().zip(row.iter().map(String::as_str)));
    let people = People::named(ctx, typed)?;
    let rulebook = Rulebook::of(columns.iter().copied());
    let mut kept = Vec::new();
    for (number, typed) in (first..).zip(&rows) {
        let mut cells = Vec::new();
        for (column, typed) in columns.iter().zip(typed) {
            let cell = people.read(&rulebook, column, typed, today);
            turn.unread(&rulebook, number, column, &cell);
            put(&mut cells, column.column, cell);
        }
        let row = Row {
            cells,
            made: turn.change,
            changed: turn.change,
            noted: Vec::new(),
        };
        kept.push(((table, number), row));
    }
    ROWS.put_all(ctx, kept.iter().map(|(key, row)| (key, row)));
    let count = kept.len() as u64;
    turn.stand.last_row += count;
    turn.stand.rows += count;
    turn.landed.made = Some(first);
    turn.land(What::Added { first, rows: count })
}

fn note(put: &Put) -> Option<Note> {
    let says_something = put.note.is_some() | put.link.is_some();
    says_something.then(|| Note {
        text: put.note.clone().unwrap_or_default(),
        link: put.link.clone(),
    })
}

impl Before {
    /// Whether the change wrote the cell of a column, or the row as a whole.
    pub(crate) fn wrote(&self, column: u32) -> bool {
        let wrote_the_row = self.how != How::Wrote;
        wrote_the_row | self.cells.iter().any(|was| was.column == column)
    }
}

/// The changes of a row after `since`, the newest first.
pub(crate) fn changes_after(
    ctx: &QueryCtx,
    (table, row): (u64, u64),
    since: u64,
) -> Result<Vec<u64>, Error> {
    let end = OF_ROW.key(&(table, row, newest_first(since)));
    let of_row = OF_ROW.prefix_of(&(table, row));
    let newer = OF_ROW.scan(ctx, program::Range::new(of_row.start, Some(end)))?;
    Ok(newer
        .into_iter()
        .map(|(_, _, change)| newest_first(change))
        .collect())
}

pub(crate) fn write(
    ctx: &ExecCtx,
    table: u64,
    rows: Vec<PutRow>,
    since: Option<u64>,
    today: Option<String>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let today = day_there(today.as_deref())?;
    let mut turn = Turn::begin(ctx, table, from)?;
    let head = turn.head.clone();
    let mut columns = BTreeMap::new();
    for put in rows.iter().flat_map(|row| &row.cells) {
        if !columns.contains_key(&put.column) {
            columns.insert(put.column.clone(), written(&head, &put.column)?);
        }
    }
    let typed = rows.iter().flat_map(|row| &row.cells);
    let typed = typed.filter_map(|put| Some((*columns.get(&put.column)?, put.to.as_str())));
    let people = People::named(ctx, typed)?;
    let rulebook = Rulebook::of(columns.values().copied());
    for PutRow { row, cells } in &rows {
        let found = turn.take(*row)?.is_some();
        if !found {
            return Err(not_found(format!(
                "table {table} has no row {row}: rows answers their numbers, and add makes new ones"
            )));
        }
        for put in cells {
            let Some(column) = columns.get(&put.column) else {
                continue;
            };
            let read = |typed: &str| people.read(&rulebook, column, typed, today);
            write_cell(&mut turn, *row, (column, &rulebook), put, since, read)?;
        }
    }
    let (rows, cells) = turn.put_down()?;
    match rows {
        0 => Ok(turn.landed),
        _ => turn.land(What::Wrote { rows, cells }),
    }
}

fn write_cell(
    turn: &mut Turn,
    row: u64,
    (column, rulebook): (&Column, &Rulebook),
    put: &Put,
    since: Option<u64>,
    read: impl Fn(&str) -> Cell,
) -> Result<(), Error> {
    let (ctx, table) = (turn.ctx, turn.table);
    let Some(held) = turn.take(row)? else {
        return Ok(());
    };
    let stands = held.cell(column.column);
    let note = note(put);
    let cell = match (&note, put.to.trim().is_empty()) {
        (Some(note), true) if !note.text.is_empty() => Cell::Missing(note.text.clone()),
        (_, true) => Cell::Empty,
        (_, false) => read(&put.to),
    };
    let stays = (cell == stands) & note.is_none();
    if stays {
        return Ok(());
    }
    let written_last = match since {
        Some(_) => WROTE.get(ctx, &(table, row, column.column))?,
        None => None,
    };
    if written_last > since {
        turn.kept(row, column, &stands);
        return Ok(());
    }
    turn.unread(rulebook, row, column, &cell);
    if let Some(held) = turn.take(row)? {
        held.set(column.column, cell, note);
    }
    Ok(())
}

pub(crate) fn delete(
    ctx: &ExecCtx,
    table: u64,
    rows: Vec<u64>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let mut turn = Turn::begin(ctx, table, from)?;
    for row in rows {
        *turn.take(row)? = None;
    }
    let (rows, _) = turn.put_down()?;
    match rows {
        0 => Ok(turn.landed),
        _ => turn.land(What::Deleted { rows }),
    }
}

/// The rows from `first` on that one change added, those that are left of them.
pub(crate) fn added(
    ctx: &QueryCtx,
    table: u64,
    first: u64,
    rows: u64,
) -> Result<Vec<(u64, Held)>, Error> {
    let start = ROWS.key(&(table, first));
    let end = ROWS.key(&(table, first.saturating_add(rows)));
    let left = ROWS.scan(ctx, program::Range::new(start, Some(end)))?;
    left.into_iter()
        .map(|((table, row), kept)| Ok((row, Held::with_notes(ctx, table, row, kept)?)))
        .collect()
}
