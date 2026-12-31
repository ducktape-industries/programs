//! One op on one table: what it finds, the rows it has in hand, and how it lands as one change that says
//! what stood before.
use std::collections::BTreeMap;

use abi::open::{Later, Open};
use program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, wrong_state};

use crate::day::{Day, DayOrder};
use crate::pick::Names;
use crate::sheet::{self, Rulebook};
use crate::state::*;
use crate::{Cell, Change, Column, Landed, Note, Row, Spot, What};

/// How many cells an answer names of those that don't read, and of those that stay.
const NAMED: usize = 20;

/// A row with where its cells are from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Held {
    pub(crate) row: Row,
    pub(crate) notes: BTreeMap<u32, Note>,
}

impl Held {
    pub(crate) fn read(ctx: &QueryCtx, table: u64, row: u64) -> Result<Option<Held>, Error> {
        match ROWS.get(ctx, &(table, row))? {
            Some(kept) => Held::with_notes(ctx, table, row, kept).map(Some),
            None => Ok(None),
        }
    }

    pub(crate) fn with_notes(
        ctx: &QueryCtx,
        table: u64,
        row: u64,
        kept: Row,
    ) -> Result<Held, Error> {
        let mut notes = BTreeMap::new();
        for column in &kept.noted {
            let note = NOTES.get(ctx, &(table, row, *column))?;
            notes.extend(note.map(|note| (*column, note)));
        }
        Ok(Held { row: kept, notes })
    }

    pub(crate) fn cell(&self, column: u32) -> Cell {
        let cell = self.row.cells.get(place(column));
        cell.cloned().unwrap_or_default()
    }

    pub(crate) fn set(&mut self, column: u32, cell: Cell, note: Option<Note>) {
        put(&mut self.row.cells, column, cell);
        match note {
            Some(note) => self.notes.insert(column, note),
            None => self.notes.remove(&column),
        };
    }

    fn all(&self) -> Vec<Was> {
        let columns = 1..=self.row.cells.len() as u32;
        let all = columns.map(|column| Was {
            column,
            cell: self.cell(column),
            note: self.notes.get(&column).map(Open::of),
        });
        all.filter(|was| (was.cell != Cell::Empty) | was.note.is_some())
            .collect()
    }

    /// The cells of it that `other` has otherwise.
    fn that_differ(&self, other: &Held) -> Vec<Was> {
        let columns = 1..=self.row.cells.len().max(other.row.cells.len()) as u32;
        let differs = |column: &u32| {
            let has_another_cell = self.cell(*column) != other.cell(*column);
            has_another_cell | (self.notes.get(column) != other.notes.get(column))
        };
        let was = |column: u32| Was {
            column,
            cell: self.cell(column),
            note: self.notes.get(&column).map(Open::of),
        };
        columns.filter(differs).map(was).collect()
    }
}

fn place(column: u32) -> usize {
    column.saturating_sub(1) as usize
}

pub(crate) fn put(cells: &mut Vec<Cell>, column: u32, cell: Cell) {
    let at = place(column);
    if cells.len() <= at {
        cells.resize(at + 1, Cell::Empty);
    }
    cells[at] = cell;
    let filled = cells.iter().rposition(|cell| *cell != Cell::Empty);
    cells.truncate(filled.map_or(0, |last| last + 1));
}

pub(crate) fn head(ctx: &QueryCtx, table: u64) -> Result<Head, Error> {
    let head = HEADS.get(ctx, &table)?;
    head.ok_or_else(|| not_found(format!("there is no table {table}: tables lists them")))
}

pub(crate) fn stand(ctx: &QueryCtx, table: u64) -> Result<Stand, Error> {
    Ok(STANDS.get(ctx, &table)?.unwrap_or_default())
}

/// The day somebody says it is where they are.
pub(crate) fn day_there(today: Option<&str>) -> Result<Option<i32>, Error> {
    let Some(today) = today else {
        return Ok(None);
    };
    match Day::read(today, DayOrder::DayFirst, None) {
        Some(day) => Ok(Some(day.day)),
        None => Err(invalid(format!(
            "today is the date it is where whoever asks is, such as 2026-12-31, and {today} is none"
        ))),
    }
}

/// The day a question is asked on, the UTC one where nobody says it.
pub(crate) fn day_asked(ctx: &QueryCtx, today: Option<&str>) -> Result<i32, Error> {
    let there = day_there(today)?;
    Ok(there.unwrap_or_else(|| Day::of_ms(ctx.env().time as i64).day))
}

impl Head {
    pub(crate) fn names(&self) -> Names<'_> {
        Names {
            columns: &self.columns,
            gone: &self.gone,
        }
    }

    pub(crate) fn all_columns(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().chain(&self.gone)
    }
}

/// The rows a turn has in hand: each as it was found, and as it is to be.
type InHand = BTreeMap<u64, (Option<Held>, Option<Held>)>;

pub(crate) struct Turn<'c> {
    pub(crate) ctx: &'c ExecCtx,
    pub(crate) table: u64,
    pub(crate) by: AccountNumber,
    from: Option<String>,
    pub(crate) head: Head,
    pub(crate) stand: Stand,
    /// The number this one's change has once it lands.
    pub(crate) change: u64,
    in_hand: InHand,
    pub(crate) landed: Landed,
}

impl<'c> Turn<'c> {
    /// Refused for a table that is not there or was taken off.
    pub(crate) fn begin(
        ctx: &'c ExecCtx,
        table: u64,
        from: Option<String>,
    ) -> Result<Turn<'c>, Error> {
        let turn = Turn::of_any(ctx, table, from)?;
        match turn.head.removed {
            Some(change) => Err(wrong_state(format!(
                "table {table} was taken off, so nothing of it can be changed: take_back with change {change} brings it back"
            ))),
            None => Ok(turn),
        }
    }

    pub(crate) fn of_any(
        ctx: &'c ExecCtx,
        table: u64,
        from: Option<String>,
    ) -> Result<Turn<'c>, Error> {
        let head = head(ctx, table)?;
        let stand = stand(ctx, table)?;
        Turn::on(ctx, table, from, head, stand)
    }

    pub(crate) fn on(
        ctx: &'c ExecCtx,
        table: u64,
        from: Option<String>,
        head: Head,
        stand: Stand,
    ) -> Result<Turn<'c>, Error> {
        Ok(Turn {
            ctx,
            table,
            by: ctx.sender_account()?,
            from: from.filter(|link| !link.trim().is_empty()),
            head,
            change: stand.change + 1,
            stand,
            in_hand: BTreeMap::new(),
            landed: Landed {
                table,
                ..Landed::default()
            },
        })
    }

    /// Takes a row in hand, once.
    pub(crate) fn take(&mut self, row: u64) -> Result<&mut Option<Held>, Error> {
        if !self.in_hand.contains_key(&row) {
            let found = Held::read(self.ctx, self.table, row)?;
            self.in_hand.insert(row, (found.clone(), found));
        }
        let (_, now) = self.in_hand.entry(row).or_default();
        Ok(now)
    }

    pub(crate) fn take_as_read(&mut self, row: u64, found: Held) {
        let both = (Some(found.clone()), Some(found));
        self.in_hand.entry(row).or_insert(both);
    }

    /// Counts and names a cell that keeps words its column doesn't take.
    pub(crate) fn unread(&mut self, rulebook: &Rulebook, row: u64, column: &Column, cell: &Cell) {
        if !rulebook.is_unread(column, cell) {
            return;
        }
        self.landed.unread += 1;
        if self.landed.unread_cells.len() < NAMED {
            self.landed.unread_cells.push(spot(row, column, cell));
        }
    }

    /// Counts and names a cell that stays as somebody wrote it meanwhile.
    pub(crate) fn kept(&mut self, row: u64, column: &Column, cell: &Cell) {
        self.landed.kept += 1;
        if self.landed.kept_cells.len() < NAMED {
            self.landed.kept_cells.push(spot(row, column, cell));
        }
    }

    /// Writes the rows in hand as they are to be, and what they were. Answers how many rows and how many
    /// cells that changed.
    pub(crate) fn put_down(&mut self) -> Result<(u64, u64), Error> {
        let (ctx, table, change) = (self.ctx, self.table, self.change);
        let mut rows = Vec::new();
        let mut before = Vec::new();
        let mut wrote = Vec::new();
        for (row, (was, now)) in std::mem::take(&mut self.in_hand) {
            let what_was = match (&was, &now) {
                (None, Some(_)) => Before {
                    how: How::Added,
                    made: 0,
                    cells: Vec::new(),
                },
                (Some(was), None) => Before {
                    how: How::Deleted,
                    made: was.row.made,
                    cells: was.all(),
                },
                (Some(was), Some(now)) => Before {
                    how: How::Wrote,
                    made: 0,
                    cells: was.that_differ(now),
                },
                (None, None) => continue,
            };
            let stays_as_it_was = (what_was.how == How::Wrote) & what_was.cells.is_empty();
            if stays_as_it_was {
                continue;
            }
            if what_was.how == How::Wrote {
                let columns = what_was.cells.iter().map(|was| was.column);
                wrote.extend(columns.map(|column| (table, row, column)));
            }
            before.push(((table, change, row), what_was));
            self.write_notes(row, was.as_ref(), now.as_ref());
            match now {
                Some(held) => {
                    let kept = Row {
                        noted: held.notes.keys().copied().collect(),
                        changed: change,
                        ..held.row
                    };
                    self.stand.rows += u64::from(was.is_none());
                    rows.push(((table, row), kept));
                }
                None => {
                    self.stand.rows = self.stand.rows.saturating_sub(1);
                    ROWS.remove(ctx, &(table, row));
                }
            }
        }
        ROWS.put_all(ctx, rows.iter().map(|(key, row)| (key, row)));
        BEFORE.put_all(ctx, before.iter().map(|(key, was)| (key, was)));
        WROTE.put_all(ctx, wrote.iter().map(|cell| (cell, &change)));
        let of_rows: Vec<(u64, u64, u64)> = (before.iter())
            .map(|((table, change, row), _)| (*table, *row, newest_first(*change)))
            .collect();
        OF_ROW.insert_all(ctx, &of_rows);
        Ok((before.len() as u64, wrote.len() as u64))
    }

    fn write_notes(&self, row: u64, was: Option<&Held>, now: Option<&Held>) {
        let none = BTreeMap::new();
        let was = was.map_or(&none, |held| &held.notes);
        let now = now.map_or(&none, |held| &held.notes);
        for column in was.keys().filter(|column| !now.contains_key(column)) {
            NOTES.remove(self.ctx, &(self.table, row, *column));
        }
        for (column, note) in now {
            if was.get(column) != Some(note) {
                NOTES.put(self.ctx, &(self.table, row, *column), note);
            }
        }
    }

    /// Lands what was done as one change.
    pub(crate) fn land(mut self, what: What) -> Result<Landed, Error> {
        let (ctx, table, change) = (self.ctx, self.table, self.change);
        self.stand = Stand {
            change,
            at: ctx.env().time,
            by: self.by,
            ..self.stand
        };
        STANDS.put(ctx, &table, &self.stand);
        let at = newest_first(change);
        if let Some(from) = &self.from {
            ASKED.insert(ctx, &(table, from.clone(), at));
        }
        let row = Change {
            change,
            by: self.by,
            at: self.stand.at,
            from: self.from,
            what,
            taken_back: Later(None),
        };
        CHANGES.put(ctx, &(table, at), &row);
        Ok(Landed {
            change,
            ..self.landed
        })
    }
}

fn spot(row: u64, column: &Column, cell: &Cell) -> Spot {
    Spot {
        row,
        column: column.name.clone(),
        text: sheet::text(column, cell),
    }
}
