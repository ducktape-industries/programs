//! Every table the program keeps, named in its interface with the row it holds.

use crate::held::{
    BRINGING, CALLER_GONE, ENDED, ENDS, FRESH, HELD, HELD_FROM, HOLDERS, NEXT, WORK,
};
use crate::rules::{BY_FRAME, NAMES, OWED, TICKETS, UNOPENED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    TICKETS.table(),
    BY_FRAME.table(),
    OWED.table(),
    UNOPENED.table(),
    NAMES.table(),
    FRESH.table(),
    HELD.table(),
    HELD_FROM.table(),
    CALLER_GONE.table(),
    HOLDERS.table(),
    WORK.table(),
    ENDS.table(),
    ENDED.table(),
    BRINGING.table(),
    NEXT.table(),
];
