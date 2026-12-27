//! A table drawn as one grid, as a person hears it. A grid has no rows to step through, so each cell
//! under the first row is heard with its column's name before its words, but in the first column,
//! whose words are what the row is about.
use crate::prelude::*;
use crate::{Div, Stateful};

pub fn table(table: Stateful<Div>, rows: usize, columns: usize) -> Stateful<Div> {
    let under = rows.saturating_sub(1) as u64;
    let said = says!(
        format!(
            "{}, {}",
            super::plural(under, "row", "rows"),
            super::plural(columns as u64, "column", "columns"),
        ),
        format!("행 {under}개, 열 {columns}개")
    );
    table
        .role(Role::Table)
        .aria_label(said)
        .aria_row_count(rows)
        .aria_column_count(columns)
}

pub fn table_cell(
    cell: Stateful<Div>,
    (row, column): (usize, usize),
    head: &str,
    words: &str,
) -> Stateful<Div> {
    let cell = cell.aria_row_index(row + 1).aria_column_index(column + 1);
    if row == 0 {
        return cell.role(Role::ColumnHeader);
    }
    let words = match words.trim() {
        "" => "empty",
        words => words,
    };
    let named = match (column, head.trim()) {
        (0, _) | (_, "") => words.to_owned(),
        (_, head) => format!("{head}: {words}"),
    };
    cell.role(Role::Cell).aria_label(named)
}
