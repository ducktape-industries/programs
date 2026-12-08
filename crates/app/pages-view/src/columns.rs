//! A table's column widths: those its page keeps, as kept, else ones that hold each column's
//! longest word whole and share the rest of the table's room by its longest line; and a drag.
use unicode_width::UnicodeWidthChar;

const WIDEST_CHARACTER_IN_EMS: f32 = 1.;
const EMS_PER_EAST_ASIAN_WIDTH_CELL: f32 = 0.5;
pub(crate) const KEPT_WIDTH_UNITS_PER_REM: f32 = 100.;

/// What one column's words ask, in rems with the cell's insets: the least width that breaks
/// none of its words, and the width its longest line takes on one line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Asks {
    pub(crate) least: f32,
    pub(crate) whole: f32,
}

pub(crate) fn asks<S: AsRef<str>>(cells: &[S], text: f32, insets: f32) -> Asks {
    let words = cells
        .iter()
        .flat_map(|cell| cell.as_ref().split_whitespace());
    let longest_word = words.map(|word| word.chars().count()).max().unwrap_or(0);
    let line_cells = |cell: &S| -> usize {
        let characters = cell.as_ref().chars();
        characters
            .map(|character| character.width().unwrap_or(0))
            .sum()
    };
    let longest_line = cells.iter().map(line_cells).max().unwrap_or(0);
    let least = longest_word as f32 * WIDEST_CHARACTER_IN_EMS * text + insets;
    let line = longest_line as f32 * EMS_PER_EAST_ASIAN_WIDTH_CELL * text + insets;
    Asks {
        least,
        whole: line.max(least),
    }
}

pub(crate) fn widths(asks: &[Asks], kept: &[u32], room: f32) -> Vec<f32> {
    let held: Vec<Option<f32>> = (0..asks.len())
        .map(|column| Some(*kept.get(column)? as f32 / KEPT_WIDTH_UNITS_PER_REM))
        .collect();
    let taken: f32 = held.iter().flatten().sum();
    let open: Vec<Asks> = (asks.iter().zip(&held))
        .filter(|(_, held)| held.is_none())
        .map(|(asks, _)| *asks)
        .collect();
    let mut shared = shared(&open, (room - taken).max(0.)).into_iter();
    (held.into_iter())
        .map(|held| held.or_else(|| shared.next()).unwrap_or_default())
        .collect()
}

fn shared(asks: &[Asks], room: f32) -> Vec<f32> {
    let whole: f32 = asks.iter().map(|asks| asks.whole).sum();
    let least: f32 = asks.iter().map(|asks| asks.least).sum();
    let every_line_fits = whole <= room;
    let spare = room - least;
    if every_line_fits {
        return asks.iter().map(|asks| asks.whole * room / whole).collect();
    }
    if spare <= 0. {
        return asks.iter().map(|asks| asks.least).collect();
    }
    let wanting = whole - least;
    (asks.iter())
        .map(|asks| asks.least + spare * (asks.whole - asks.least) / wanting)
        .collect()
}

/// A column being dragged: its table, the widths drawn when the drag began, the narrowest it
/// goes (its cell's insets), and how far it has moved, in rems.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sizing {
    pub(crate) table: u64,
    pub(crate) column: usize,
    pub(crate) from: Vec<f32>,
    pub(crate) narrowest: f32,
    pub(crate) moved: f32,
}

impl Sizing {
    pub(crate) fn begun(table: u64, column: usize, from: Vec<f32>, narrowest: f32) -> Self {
        Sizing {
            table,
            column,
            from,
            narrowest,
            moved: 0.,
        }
    }

    pub(crate) fn drags(&self, other: &Sizing) -> bool {
        (self.table == other.table) & (self.column == other.column)
    }

    pub(crate) fn widths(&self) -> Vec<f32> {
        let mut widths = self.from.clone();
        if let Some(width) = widths.get_mut(self.column) {
            *width = (*width + self.moved).max(self.narrowest);
        }
        widths
    }

    pub(crate) fn kept(&self) -> Vec<u32> {
        (self.widths().into_iter())
            .map(|width| (width * KEPT_WIDTH_UNITS_PER_REM).round() as u32)
            .collect()
    }
}

#[cfg(test)]
mod tests;
