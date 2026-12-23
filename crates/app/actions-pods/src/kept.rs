//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{OFFERED, ON_A_MACHINE, PODS, PROGRESS, RUNS, STARTED};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    OFFERED.table(),
    RUNS.table(),
    PODS.table(),
    STARTED.table(),
    ON_A_MACHINE.table(),
    PROGRESS.table(),
];
