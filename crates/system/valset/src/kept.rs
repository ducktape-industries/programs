//! Every table the program keeps, named in its interface with the row it holds.

use crate::notices::{REPORTS, TOLD};
use crate::rules::{
    BLOCK_TIME, CAP, DECIDED, DOOR, DROPPED, HALOLESS, MEMBERS, PREPARATION, QUERIES, RUNS, SENT,
    SPEAKS, SPENDING, SPENT, VOTES,
};
use crate::schedule::{DECISIONS, UPDATED};
use ::program::schema::Table;
use valset_contract::protocol::{CHANGES, CORES, LATEST, START, TURNS};

pub(crate) const TABLES: &[Table] = &[
    START.table(),
    CHANGES.table(),
    LATEST.table(),
    CORES.table(),
    TURNS.table(),
    UPDATED.table(),
    DECISIONS.table(),
    MEMBERS.table(),
    CAP.table(),
    DOOR.table(),
    QUERIES.table(),
    SPENT.table(),
    VOTES.table(),
    HALOLESS.table(),
    SPEAKS.table(),
    RUNS.table(),
    crate::web::WEB.table(),
    SENT.table(),
    DECIDED.table(),
    DROPPED.table(),
    SPENDING.table(),
    BLOCK_TIME.table(),
    PREPARATION.table(),
    TOLD.table(),
    REPORTS.table(),
    crate::asked::ASKED.table(),
    crate::asked::NEWEST.table(),
];
