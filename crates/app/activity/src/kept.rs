//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{ACTED, COUNTED, COUNTED_FROM, DAYS, NAMES, USED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    ACTED.table(),
    ACTED.packs_table(),
    USED.table(),
    DAYS.table(),
    COUNTED_FROM.table(),
    COUNTED.table(),
    NAMES.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
