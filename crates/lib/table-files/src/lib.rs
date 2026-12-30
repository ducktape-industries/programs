//! The rows of an Excel or CSV file as values, whatever wrote it, rows written as such a file, and the
//! words of cells that were copied from a sheet.
//! Nothing here knows of a table on a network: a cell is what the file says it is.
mod copied;
mod csv;
mod excel;
mod format;
mod own_row;
mod written;
mod xml;
mod zip;

pub use copied::copied;
pub use written::{Column, Holds, Said, Wears as Shows, csv, excel};

/// Why a file has no rows to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread {
    /// An `.xls` from before 2007, or a file with a password on it.
    OldOrLocked,
    /// It ends early, its parts do not fit together, or it holds no words at all, as a picture.
    Broken,
    /// Nothing is in any of its cells.
    Empty,
}

/// One sheet of a file, with its rows that hold something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Row>,
}

/// A row by its number in the file, the first being 1.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub at: u32,
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub is: Is,
    pub wears: Wears,
    /// The formula it comes from, where that reads its own row alone: `{#3}/{#2}` for `=C7/B7` in row 7.
    pub formula: Option<String>,
}

/// What a cell holds. A number is as many digits as the file shows, never what is left over of
/// counting in halves.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Is {
    #[default]
    Nothing,
    Text(String),
    Number(String),
    /// A day counted from 1 January 1970, and the second of it.
    Day(i32, Option<u32>),
    /// A second of the day.
    Time(u32),
    Yes(bool),
    /// What a formula that came to nothing says, such as `#DIV/0!`.
    Fault(String),
}

/// How the file has a number drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Wears {
    #[default]
    Plain,
    Percent,
    /// A currency by its three letters, or by the sign alone where the file says no more.
    Money(String),
}

impl Is {
    pub fn is_nothing(&self) -> bool {
        matches!(self, Is::Nothing)
    }
}

const PACKED: &[u8] = b"PK\x03\x04";
const BEFORE_2007: &[u8] = b"\xd0\xcf\x11\xe0";

/// The sheets of a file that hold something, by what its bytes are and not by its name.
pub fn read(bytes: &[u8]) -> Result<Vec<Sheet>, Unread> {
    if bytes.starts_with(BEFORE_2007) {
        return Err(Unread::OldOrLocked);
    }
    let sheets = match bytes.starts_with(PACKED) {
        true => excel::read(bytes).ok_or(Unread::Broken)?,
        false => vec![csv::read(bytes).ok_or(Unread::Broken)?],
    };
    let filled = sheets.into_iter().filter(|sheet| !sheet.rows.is_empty());
    let filled: Vec<Sheet> = filled.collect();
    match filled.is_empty() {
        true => Err(Unread::Empty),
        false => Ok(filled),
    }
}

#[cfg(test)]
mod tests;
