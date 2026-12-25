//! Every table the program keeps, named in its interface with the row it holds.

use crate::reads::READERS;
use crate::rules::{LISTS, NAMES};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    READERS.table(),
    LISTS.table(),
    NAMES.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
