//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{
    CAP, DECIDED, DOOR, HALOLESS, MEMBERS, QUERIES, SENT, SPEAKS, SPENDING, SPENT, VOTES,
};
use ::program::schema::Table;
use valset_contract::protocol::{CHANGES, CORES, LATEST, START};

pub(crate) const TABLES: &[Table] = &[
    START.table(),
    CHANGES.table(),
    LATEST.table(),
    CORES.table(),
    MEMBERS.table(),
    CAP.table(),
    DOOR.table(),
    QUERIES.table(),
    SPENT.table(),
    VOTES.table(),
    HALOLESS.table(),
    SPEAKS.table(),
    crate::web::WEB.table(),
    SENT.table(),
    DECIDED.table(),
    SPENDING.table(),
];
