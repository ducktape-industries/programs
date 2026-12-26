//! Whether a step over a table still fits it. A cell's column is its place in its row and has no id,
//! so a row or a column comes back only among the ones it went from.
use std::collections::BTreeSet;

use pages_contract::BlockId;

use crate::block::{Kind, Shape};
use crate::sync::{Says, Want};

/// The blocks a step goes from, those it leads to, and those that stand now, in reading order.
pub(super) type Sides<'a> = [&'a [Want]; 3];

/// A block as a page shows it: what it says, and the rows it holds with the cells of each.
struct Grid<'a> {
    says: &'a Says,
    rows: Vec<(BlockId, Vec<&'a Want>)>,
}

impl<'a> Grid<'a> {
    fn of(laid: &'a [Want], table: BlockId) -> Option<Self> {
        let at = laid.iter().position(|want| want.id == table)?;
        let mut rows: Vec<(BlockId, Vec<&Want>)> = Vec::new();
        for want in &laid[at + 1..] {
            if want.parent == Some(table) {
                rows.push((want.id, Vec::new()));
                continue;
            }
            match rows.last_mut() {
                Some((row, cells)) if want.parent == Some(*row) => cells.push(want),
                _ => break,
            }
        }
        let says = &laid[at].says;
        Some(Grid { says, rows })
    }

    fn cells(&self, row: BlockId) -> Option<&[&Want]> {
        let found = self.rows.iter().find(|(id, _)| *id == row)?;
        Some(&found.1)
    }

    fn has_the_rows_of(&self, other: &Grid) -> bool {
        let mut rows = other.rows.iter();
        rows.all(|(row, _)| self.cells(*row).is_some())
    }

    fn has_the_cells_of(&self, other: &Grid) -> bool {
        self.rows.iter().all(|(row, cells)| {
            let ids = cells.iter().map(|cell| cell.id);
            let theirs = other.cells(*row);
            theirs.is_none_or(|theirs| ids.eq(theirs.iter().map(|cell| cell.id)))
        })
    }

    fn columns(&self) -> usize {
        match &self.says.kind {
            Kind::Table { aligns } | Kind::SizedTable { aligns, .. } => aligns.len(),
            _ => 0,
        }
    }

    fn words(&self) -> impl Iterator<Item = (BlockId, &str)> {
        let cells = self.rows.iter().flat_map(|(_, cells)| cells);
        cells.map(|cell| (cell.id, cell.says.text.as_str()))
    }

    fn says_as(&self, was: &Grid, but: &Grid) -> bool {
        let stay: BTreeSet<BlockId> = but.words().map(|(cell, _)| cell).collect();
        let was: BTreeSet<(BlockId, &str)> = was.words().collect();
        let mut go = self.words().filter(|(cell, _)| !stay.contains(cell));
        go.all(|said| was.contains(&said))
    }
}

pub(super) fn fits(table: BlockId, sides: Sides) -> bool {
    let [Some(from), Some(to), Some(now)] = sides.map(|laid| Grid::of(laid, table)) else {
        return true;
    };
    let [was, is_to_be, is] = [&from, &to, &now].map(|grid| &grid.says.kind);
    let turns = was.is_table() != is_to_be.is_table();
    let moves_columns = turns | !to.has_the_cells_of(&from);
    let puts_a_row_back = !from.has_the_rows_of(&to);
    let has_its_columns = now.has_the_cells_of(&from) & (now.columns() == from.columns());
    let has_its_rows = from.has_the_rows_of(&now) & now.says_as(&from, &to);

    let kind_fits = (was == is_to_be) | (was == is);
    let words_fit = !turns | (from.says.text == now.says.text);
    let columns_fit = !(moves_columns | puts_a_row_back) | has_its_columns;
    let rows_fit = !moves_columns | has_its_rows;
    kind_fits & words_fit & columns_fit & rows_fit
}

pub(super) fn all_fit(sides: Sides) -> bool {
    let [from, to, _] = sides;
    let tables = from
        .iter()
        .chain(to)
        .filter(|want| want.says.kind.is_table());
    let tables: BTreeSet<BlockId> = tables.map(|want| want.id).collect();
    tables.into_iter().all(|table| fits(table, sides))
}
