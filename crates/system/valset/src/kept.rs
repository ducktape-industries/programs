//! Every table the program keeps, named in its interface with the row it holds.

use crate::followed::PUT_OFF;
use crate::notices::TOLD;
use crate::rules::{
    BLOCK_TIME, CAP, DECIDED, DOOR, DROPPED, HALOLESS, MEMBERS, MOVED, PREPARATION, QUERIES, RUNS,
    SENT, SPEAKS, SPENDING, SPENT, STOOD, VOTES,
};
use crate::schedule::{DECISIONS, RULES_DECIDED, UPDATED};
use ::program::schema::Table;
use valset_contract::protocol::{AWAITED, CHANGES, CORES, LATEST, START, TURNS};

pub(crate) const TABLES: &[Table] = &[
    START.table(),
    CHANGES.table(),
    LATEST.table(),
    CORES.table(),
    TURNS.table(),
    AWAITED.table(),
    UPDATED.table(),
    DECISIONS.table(),
    RULES_DECIDED.table(),
    MEMBERS.table(),
    STOOD.table(),
    CAP.table(),
    DOOR.table(),
    crate::ended::OVER.table(),
    QUERIES.table(),
    SPENT.table(),
    VOTES.table(),
    PUT_OFF.table(),
    HALOLESS.table(),
    SPEAKS.table(),
    RUNS.table(),
    crate::web::WEB.table(),
    SENT.table(),
    DECIDED.table(),
    DROPPED.table(),
    MOVED.table(),
    SPENDING.table(),
    BLOCK_TIME.table(),
    PREPARATION.table(),
    TOLD.table(),
    crate::passed::PASSED.table(),
    crate::passed::IN_ORDER.table(),
    crate::asked::ASKED.table(),
    crate::asked::UNDER.table(),
    crate::askers::ASKERS.table(),
    crate::entrusted::STAND.table(),
    crate::entrusted::MOVED_ON.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
