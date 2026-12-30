//! Taking changes back: each cell, row and piece goes back to what it was before a change, where nobody
//! wrote it since. It lands as a change of its own, which can be taken back in turn.
use std::collections::BTreeSet;

use abi::open::{Later, Open};
use program::{Error, ExecCtx, invalid, not_found, wrong_state};

use crate::rows::{added, changes_after};
use crate::shape::keep;
use crate::state::*;
use crate::turn::{Held, Turn};
use crate::{Change, Landed, Note, What};

struct Back<'c> {
    turn: Turn<'c>,
    /// The changes this one takes back, and those that go on since what took them back is taken back.
    undone: BTreeSet<u64>,
    redone: BTreeSet<u64>,
}

fn change(ctx: &ExecCtx, table: u64, change: u64) -> Result<Change, Error> {
    let kept = CHANGES.get(ctx, &(table, newest_first(change)))?;
    kept.ok_or_else(|| {
        not_found(format!(
            "table {table} has no change {change}: changes lists them, the newest first"
        ))
    })
}

pub(crate) fn take_back(
    ctx: &ExecCtx,
    table: u64,
    changes: Vec<u64>,
    from: Option<String>,
) -> Result<Landed, Error> {
    let turn = Turn::of_any(ctx, table, from)?;
    let was = turn.head.clone();
    let mut back = Back {
        turn,
        undone: BTreeSet::new(),
        redone: BTreeSet::new(),
    };
    let changes: BTreeSet<u64> = changes.into_iter().collect();
    let mut pieces = Vec::new();
    for number in changes.iter().rev() {
        pieces.extend(back.undo(*number)?);
    }
    let Back {
        mut turn,
        undone,
        redone,
    } = back;
    let (rows, _) = turn.put_down()?;
    let changed_nothing = (rows == 0) & pieces.is_empty();
    if changed_nothing {
        return Ok(turn.landed);
    }
    for (numbers, by) in [(&redone, None), (&undone, Some(turn.change))] {
        for number in numbers {
            let mut kept = change(ctx, table, *number)?;
            kept.taken_back = Later(by);
            CHANGES.put(ctx, &(table, newest_first(*number)), &kept);
        }
    }
    if !pieces.is_empty() {
        keep(&turn, &was, &pieces);
    }
    let changes = undone.into_iter().rev().collect();
    turn.land(What::TookBack { changes, rows })
}

fn noted(note: Option<Open<Note>>) -> Option<Note> {
    note.and_then(|note| note.read())
}

impl Back<'_> {
    fn is_undone(&self, change: &Change) -> bool {
        let was_undone = change.taken_back.0.is_some() & !self.redone.contains(&change.change);
        was_undone | self.undone.contains(&change.change)
    }

    fn undo(&mut self, number: u64) -> Result<Vec<Piece>, Error> {
        let (ctx, table) = (self.turn.ctx, self.turn.table);
        let taken = change(ctx, table, number)?;
        if self.is_undone(&taken) {
            let by = taken.taken_back.0.unwrap_or(number);
            return Err(wrong_state(format!(
                "change {number} was taken back already, by change {by}: take that one back to have it again"
            )));
        }
        let is_removed_by_another = self.turn.head.removed.filter(|removed| *removed != number);
        if let Some(removed) = is_removed_by_another {
            return Err(wrong_state(format!(
                "table {table} was taken off by change {removed}: take that one back first"
            )));
        }
        match &taken.what {
            What::Made => {
                return Err(invalid(format!(
                    "change {number} made the table: remove takes it off every list"
                )));
            }
            What::Added { first, rows } => {
                for (row, held) in added(ctx, table, *first, *rows)? {
                    self.turn.take_as_read(row, held);
                    self.unadd(row, number)?;
                }
            }
            What::TookBack { changes, .. } => self.redone.extend(changes),
            _ => {}
        }
        let of_the_change = BEFORE.prefix_of(&(table, number));
        for ((_, _, row), before) in BEFORE.scan(ctx, of_the_change)? {
            self.turn_back(row, before, number)?;
        }
        self.undone.insert(number);
        let landing = self.turn.change;
        let pieces = PIECES.get(ctx, &(table, number))?.unwrap_or_default();
        let turned = pieces.into_iter().rev();
        Ok(turned
            .filter_map(|piece| self.turn.head.turn_back(piece, landing))
            .collect())
    }

    /// Whether a row, or one cell of it, stands as a change left it. What was written since and taken
    /// back again leaves no trace.
    fn is_as_left(&self, row: u64, column: Option<u32>, by: u64) -> Result<bool, Error> {
        let (ctx, table) = (self.turn.ctx, self.turn.table);
        let written_last = match column {
            Some(column) => WROTE.get(ctx, &(table, row, column))?,
            None => None,
        };
        if written_last == Some(by) {
            return Ok(true);
        }
        for number in changes_after(ctx, (table, row), by)? {
            let later = change(ctx, table, number)?;
            let took_back_later_ones = match &later.what {
                What::TookBack { changes, .. } => changes.iter().all(|change| *change > by),
                _ => false,
            };
            if self.is_undone(&later) | took_back_later_ones {
                continue;
            }
            let wrote = match column {
                Some(column) => BEFORE
                    .get(ctx, &(table, number, row))?
                    .is_some_and(|before| before.wrote(column)),
                None => true,
            };
            if wrote {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Takes a row away that a change added, unless somebody wrote it since.
    fn unadd(&mut self, row: u64, by: u64) -> Result<(), Error> {
        let Some(held) = self.turn.take(row)?.clone() else {
            return Ok(());
        };
        let is_as_left = (held.row.changed == by) || self.is_as_left(row, None, by)?;
        if is_as_left {
            *self.turn.take(row)? = None;
            return Ok(());
        }
        let head = self.turn.head.clone();
        if let Some(first) = head.columns.first() {
            self.turn.kept(row, first, &held.cell(first.column));
        }
        Ok(())
    }

    fn turn_back(&mut self, row: u64, before: Before, by: u64) -> Result<(), Error> {
        match before.how {
            How::Added => return self.unadd(row, by),
            How::Deleted => {
                let mut held = Held::default();
                held.row.made = before.made;
                for was in before.cells {
                    held.set(was.column, was.cell, noted(was.note));
                }
                let stands = self.turn.take(row)?;
                if stands.is_none() {
                    *stands = Some(held);
                }
                return Ok(());
            }
            How::Wrote => {}
        }
        for was in before.cells {
            let Some(held) = self.turn.take(row)?.clone() else {
                return Ok(());
            };
            let column = was.column;
            if self.is_as_left(row, Some(column), by)? {
                if let Some(held) = self.turn.take(row)? {
                    held.set(column, was.cell, noted(was.note));
                }
                continue;
            }
            let head = self.turn.head.clone();
            let named = head.all_columns().find(|one| one.column == column);
            if let Some(named) = named {
                self.turn.kept(row, named, &held.cell(column));
            }
        }
        Ok(())
    }
}
