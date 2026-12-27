//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    CALLED, DUE, ENTRIES, LAST_RUN, LINE, NAMES, NEXT, START, TIMED, TIMES, TOLD, TURN,
};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    ENTRIES.table(),
    DUE.table(),
    TIMED.table(),
    TIMES.table(),
    NEXT.table(),
    TOLD.table(),
    CALLED.table(),
    LAST_RUN.table(),
    START.table(),
    NAMES.table(),
    LINE.table(),
    TURN.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
