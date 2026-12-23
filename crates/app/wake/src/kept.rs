//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    BY_ACCOUNT, BY_PROGRAM, CHANGE_WAKES, CLEAR_BY, CLEAR_COUNT, CLEAR_WAKES, DECIDED, ENTRIES,
    FANNING, FILE_COUNT, FILE_WAKES, FIRED, FORGE_COUNT, HEARD_PLACES, HEARD_PROGRAMS, HEARING,
    LAST, LEFT_TOLD, LISTENERS, MARKS, PATH_WAKES, PODS, PROGRAM_WAKES, REF_WAKES, SCHEDULED,
    STATUS_WAKES, SUBSCRIBING, TELLING, WAKE_REFS, WAKES,
};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    WAKES.table(),
    BY_ACCOUNT.table(),
    LAST.table(),
    ENTRIES.table(),
    SCHEDULED.table(),
    PODS.table(),
    REF_WAKES.table(),
    WAKE_REFS.table(),
    CHANGE_WAKES.table(),
    LISTENERS.table(),
    LEFT_TOLD.table(),
    FORGE_COUNT.table(),
    FILE_WAKES.table(),
    PATH_WAKES.table(),
    STATUS_WAKES.table(),
    FIRED.table(),
    FANNING.table(),
    CLEAR_WAKES.table(),
    CLEAR_BY.table(),
    CLEAR_COUNT.table(),
    FILE_COUNT.table(),
    PROGRAM_WAKES.table(),
    BY_PROGRAM.table(),
    DECIDED.table(),
    HEARD_PROGRAMS.table(),
    HEARING.table(),
    TELLING.table(),
    MARKS.table(),
    HEARD_PLACES.table(),
    SUBSCRIBING.table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
