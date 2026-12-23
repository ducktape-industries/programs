//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{ACTED, NAMING, USED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    ACTED.table(),
    USED.table(),
    NAMING.rows_table(),
    NAMING.walk_table(),
];
