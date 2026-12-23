//! Every table the program keeps, named in its interface with the row it holds.

use crate::reads::READERS;
use crate::rules::{LISTS, NAMING};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    READERS.table(),
    LISTS.table(),
    NAMING.rows_table(),
    NAMING.walk_table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
