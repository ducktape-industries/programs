//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    ASKS, BY_COMMIT, BY_EVENT, BY_RUN, CHECKS, HOLDING_OUTPUTS_BY_LANE, KEEP_STARTED, LAST_CHECK,
    LAST_RUN, LINES, MET, NAMED, NEEDS, OFFERING, OUTPUTS, QUEUED, RETIRED_FROM, RUNNERS, RUNS,
    TIME_LIMITS,
};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    RUNS.table(),
    CHECKS.table(),
    BY_COMMIT.table(),
    BY_RUN.table(),
    LINES.table(),
    QUEUED.table(),
    OFFERING.table(),
    RUNNERS.table(),
    LAST_RUN.table(),
    LAST_CHECK.table(),
    ASKS.table(),
    NEEDS.table(),
    NAMED.table(),
    MET.table(),
    OUTPUTS.table(),
    BY_EVENT.table(),
    KEEP_STARTED.table(),
    TIME_LIMITS.table(),
    HOLDING_OUTPUTS_BY_LANE.table(),
    RETIRED_FROM.table(),
];
