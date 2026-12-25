//! A table as the keys grow it and take it back: a row below the last, an empty row rubbed out, and
//! an empty table gone back to a paragraph.
use pages_contract::BlockId;

use super::{Cell, Doc, TableLine};
use crate::block::{Kind, Shape};
use crate::blocks;
use crate::find::Place;
use crate::inline::Inline;

impl TableLine {
    pub(super) fn of(words: &[Inline], next: &mut u64) -> Self {
        TableLine {
            id: blocks::mint(next),
            cells: (words.iter())
                .map(|words| Cell::of(blocks::mint(next), words))
                .collect(),
            moved: 0,
        }
    }
}

impl Doc {
    pub(crate) fn cell_below(&self, table: BlockId, cell: BlockId) -> Option<Place> {
        let below = self.row(table)?.cell_beside(cell, true)?;
        Some(Place::Cell(table, below))
    }

    pub(crate) fn add_row_below(&mut self, table: BlockId, cell: BlockId) -> Option<Place> {
        let row = self.row(table)?;
        let line = row.line_at(row.line_holding(cell)?);
        let column = row.column_of(cell)?;
        let columns = row.lines.iter().map(|line| line.cells.len()).max()?;
        let words = vec![Inline::default(); columns];
        let new = TableLine::of(&words, &mut self.next);
        let lands = new.cells.get(column)?.id;
        self.reshaped();
        let row = self.row_mut(table)?;
        row.block.rows.insert(line + 1, words);
        row.lines.insert(line + 1, new);
        Some(Place::Cell(table, lands))
    }

    pub(crate) fn rub_out(&mut self, table: BlockId, cell: BlockId) -> Option<Place> {
        let row = self.row(table)?;
        let line = row.line_at(row.line_holding(cell)?);
        let is_blank = |cells: &Vec<Inline>| cells.iter().all(|cell| cell.text.is_empty());
        let rows = &row.block.rows;
        let was_never_written = (line == 0) & rows.iter().all(is_blank);
        if was_never_written {
            self.turn_into(table, Kind::Paragraph);
            return Some(Place::Block(table));
        }
        let goes = (line > 0) & rows.get(line).is_some_and(is_blank);
        let above = row.cell_beside(cell, false).filter(|_| goes)?;
        self.reshaped();
        let row = self.row_mut(table)?;
        row.block.rows.remove(line);
        row.lines.remove(line);
        Some(Place::Cell(table, above))
    }

    pub(crate) fn set_down(&mut self, id: BlockId, kind: Kind) -> Option<Place> {
        let is_a_table = kind.is_table();
        let row = self.row(id)?;
        let holds_nothing = row.block.inline.text.is_empty() & row.children.is_empty();
        let gives_its_place = holds_nothing & (row.block.kind != Kind::Title);
        let made = match gives_its_place {
            true => {
                self.turn_into(id, kind);
                id
            }
            false => self.add_after(id, kind)?,
        };
        if is_a_table {
            return self.words_of(made, true);
        }
        let below = self.add_after(made, Kind::Paragraph)?;
        Some(Place::Block(below))
    }
}
