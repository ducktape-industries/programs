//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{
    ASKED, BRINGS, BY, FOLDED, HOOKS, LANDED, NAMESPACES, OWNERS, PREPARED, PROGRAMS, RENAMED,
    SCHEDULE, TOLD, TURN, UNLANDED, UNLANDED_SO_FAR, UPDATERS, VIEWS, WAITING, WAITING_KEPT,
};
use ::program::schema::Table;
use programs_contract::tables::ROLES;

pub(crate) const TABLES: &[Table] = &[
    PROGRAMS.table(),
    VIEWS.table(),
    HOOKS.table(),
    OWNERS.table(),
    NAMESPACES.table(),
    ROLES.table(),
    SCHEDULE.table(),
    FOLDED.table(),
    BY.table(),
    RENAMED.table(),
    ASKED.table(),
    LANDED.table(),
    UNLANDED.table(),
    UNLANDED_SO_FAR.table(),
    TOLD.table(),
    UPDATERS.table(),
    BRINGS.table(),
    WAITING.table(),
    WAITING_KEPT.table(),
    TURN.table(),
    PREPARED.table(),
];
