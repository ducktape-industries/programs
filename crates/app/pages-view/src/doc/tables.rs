//! A table as its writer grows it and takes it back, each beside the caret's cell: a row or a column
//! more or less, an empty row rubbed out, and a table nothing is written in gone back to a paragraph.
use pages_contract::BlockId;

use super::{Cell, Doc, Row, TableLine};
use crate::block::{Column, Kind, Shape};
use crate::blocks;
use crate::find::Place;
use crate::inline::Inline;

/// What a writer asks of the table their caret is in, beside the caret's cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    /// A row under the caret's
    AddRow,
    /// A column after the caret's, laid as it is
    AddColumn,
    /// The caret's row; the only one stays, emptied
    DeleteRow,
    /// The caret's column; the only one stays, emptied
    DeleteColumn,
}

fn is_blank(cells: &[Inline]) -> bool {
    cells.iter().all(|cell| cell.text.is_empty())
}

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

impl Row {
    fn put_line(&mut self, at: usize, columns: usize, next: &mut u64) {
        let words = vec![Inline::default(); columns];
        self.lines.insert(at, TableLine::of(&words, next));
        self.block.rows.insert(at, words);
    }

    fn take_line(&mut self, at: usize) {
        self.lines.remove(at);
        self.block.rows.remove(at);
    }

    fn put_column(&mut self, at: usize, laid: Column, next: &mut u64) {
        for (cells, line) in self.block.rows.iter_mut().zip(&mut self.lines) {
            let at = at.min(cells.len());
            let words = Inline::default();
            line.cells.insert(at, Cell::of(blocks::mint(next), &words));
            cells.insert(at, words);
        }
        self.block.kind = self.block.kind.with_column(at, laid);
    }

    fn take_column(&mut self, at: usize) {
        for (cells, line) in self.block.rows.iter_mut().zip(&mut self.lines) {
            if at < cells.len() {
                line.cells.remove(at);
                cells.remove(at);
            }
        }
        self.block.kind = self.block.kind.without_column(at);
    }

    fn is_blank(&self) -> bool {
        self.block.rows.iter().all(|cells| is_blank(cells))
    }

    fn columns(&self) -> usize {
        let columns = self.lines.iter().map(|line| line.cells.len());
        columns.max().unwrap_or_default()
    }
}

impl Doc {
    pub(crate) fn cell_below(&self, table: BlockId, cell: BlockId) -> Option<Place> {
        let below = self.row(table)?.cell_beside(cell, true)?;
        Some(Place::Cell(table, below))
    }

    fn cell_at(&self, table: BlockId, line: usize, column: usize) -> Option<Place> {
        let lines = &self.row(table)?.lines;
        let cells = &lines.get(line).or(lines.last())?.cells;
        let cell = cells.get(column).or(cells.last())?;
        Some(Place::Cell(table, cell.id))
    }

    pub(crate) fn reshape(&mut self, table: BlockId, cell: BlockId, ask: Ask) -> Option<Place> {
        let row = self.row(table)?;
        let line = row.line_at(row.line_holding(cell)?);
        let column = row.column_of(cell)?;
        let (rows, columns) = (row.lines.len(), row.columns());
        let is_the_only_one = match ask {
            Ask::AddRow | Ask::AddColumn => false,
            Ask::DeleteRow => rows == 1,
            Ask::DeleteColumn => columns == 1,
        };
        if is_the_only_one & row.is_blank() {
            return self.unmake(table);
        }
        let mut next = self.next;
        self.reshaped();
        let row = self.row_mut(table)?;
        let laid = row.block.kind.column(column);
        let (line, column) = match ask {
            Ask::AddRow => {
                row.put_line(line + 1, columns, &mut next);
                (line + 1, column)
            }
            Ask::AddColumn => {
                row.put_column(column + 1, laid, &mut next);
                (line, column + 1)
            }
            Ask::DeleteRow => {
                row.take_line(line);
                if is_the_only_one {
                    row.put_line(0, columns, &mut next);
                }
                (line, column)
            }
            Ask::DeleteColumn => {
                row.take_column(column);
                if is_the_only_one {
                    row.put_column(0, laid, &mut next);
                }
                (line, column)
            }
        };
        self.next = next;
        self.cell_at(table, line, column)
    }

    pub(crate) fn rub_out(&mut self, table: BlockId, cell: BlockId) -> Option<Place> {
        let row = self.row(table)?;
        let line = row.line_at(row.line_holding(cell)?);
        let was_never_written = (line == 0) & row.is_blank();
        if was_never_written {
            return self.unmake(table);
        }
        let words = row.block.rows.get(line)?;
        let goes = (line > 0) & is_blank(words);
        let above = row.cell_beside(cell, false).filter(|_| goes)?;
        self.reshape(table, cell, Ask::DeleteRow)?;
        Some(Place::Cell(table, above))
    }

    fn unmake(&mut self, table: BlockId) -> Option<Place> {
        self.turn_into(table, Kind::Paragraph);
        Some(Place::Block(table))
    }

    /// Whether what is set down at `id` takes its place: a line that holds nothing, but the title's.
    pub(crate) fn gives_its_place(&self, id: BlockId) -> bool {
        self.row(id).is_some_and(|row| {
            let is_a_line = row.block.kind.has_field() & (row.block.kind != Kind::Title);
            is_a_line & row.block.inline.text.is_empty() & row.children.is_empty()
        })
    }

    /// Puts a block of `kind` in the place of the empty line `id`, or under what `id` holds.
    pub(super) fn puts_at(&mut self, id: BlockId, kind: Kind) -> Option<BlockId> {
        match self.gives_its_place(id) {
            true => {
                self.turn_into(id, kind);
                Some(id)
            }
            false => self.add_after(id, kind),
        }
    }

    pub(crate) fn set_down(&mut self, id: BlockId, kind: Kind) -> Option<Place> {
        let is_a_table = kind.is_table();
        let made = self.puts_at(id, kind)?;
        if is_a_table {
            return self.words_of(made, true);
        }
        let below = self.add_after(made, Kind::Paragraph)?;
        Some(Place::Block(below))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_put_back_is_laid_as_it_was() {
        let aligns = || vec!["left".to_owned(), "right".to_owned()];
        let plain = Kind::Table { aligns: aligns() };
        let sized = Kind::SizedTable {
            aligns: aligns(),
            widths: vec![120, 300],
        };
        for table in [plain, sized] {
            for at in 0..2 {
                let left = table.without_column(at);
                assert_eq!(left.with_column(at, table.column(at)), table, "{at}");
            }
        }
    }
}
