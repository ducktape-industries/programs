//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{BY_FRAME, NAMES, OWED, TICKETS, UNOPENED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    TICKETS.table(),
    BY_FRAME.table(),
    OWED.table(),
    UNOPENED.table(),
    NAMES.table(),
];
