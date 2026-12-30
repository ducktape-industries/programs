//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    AHEAD, CALLED, DUE, ENTRIES, GIVEN, HEADS, LAST_RUN, LINE, NAMES, NEXT, NOTED, QUEUED, QUEUES,
    START, TIMED, TIMES, TOLD, TURN, TURNS,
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
    QUEUED.table(),
    QUEUES.table(),
    HEADS.table(),
    AHEAD.table(),
    TURNS.table(),
    GIVEN.table(),
    NOTED.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
