//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{DUE, ENTRIES, LAST_RUN, NAMING, NEXT, START, TIMED, TIMES, TOLD};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    ENTRIES.table(),
    DUE.table(),
    TIMED.table(),
    TIMES.table(),
    NEXT.table(),
    NAMING.rows_table(),
    NAMING.walk_table(),
    TOLD.table(),
    LAST_RUN.table(),
    START.table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
