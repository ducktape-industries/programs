//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{ACTED, COUNTED, COUNTED_FROM, DAYS, NAMING, USED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    ACTED.table(),
    USED.table(),
    DAYS.table(),
    COUNTED_FROM.table(),
    COUNTED.table(),
    NAMING.rows_table(),
    NAMING.walk_table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
