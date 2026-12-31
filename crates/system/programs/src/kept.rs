//! Every table the program keeps, named in its interface with the row it holds.

use crate::keys::{SETTLED, UNSETTLED};
use crate::laid::{ALL_DECLARED, ALL_LAID, DECLARES, INTERFACES_TO, LAID};
use crate::ran::{BROUGHT, RAN, RAN_FROM};
use crate::rules::{
    ASKED, BEFORE, BRINGS, BY, CALLED, CAME_IN, FOLDED, HOOKS, INDEXED, LANDED, NAMES, NAMESPACES,
    OWNERS, PREPARED, RENAMED, SCHEDULE, TOGETHER, TOLD, TOUCHING, TURN, UNLANDED, UNLANDED_SO_FAR,
    UPDATERS, VIEWS, WAITING, WAITING_KEPT,
};
use crate::turns::{NEEDS, SAID, TAKEN_UP};
use ::program::schema::Table;
use programs_contract::tables::{PROGRAMS, ROLES};

pub(crate) const TABLES: &[Table] = &[
    PROGRAMS.table(),
    VIEWS.table(),
    HOOKS.table(),
    OWNERS.table(),
    NAMESPACES.table(),
    ROLES.table(),
    SCHEDULE.table(),
    TOUCHING.table(),
    FOLDED.table(),
    BY.table(),
    RENAMED.table(),
    NAMES.table(),
    CALLED.table(),
    INDEXED.table(),
    ASKED.table(),
    LANDED.table(),
    UNLANDED.table(),
    UNLANDED_SO_FAR.table(),
    TOLD.table(),
    NEEDS.table(),
    SAID.table(),
    TAKEN_UP.table(),
    BEFORE.table(),
    UPDATERS.table(),
    BRINGS.table(),
    WAITING.table(),
    WAITING_KEPT.table(),
    TURN.table(),
    CAME_IN.table(),
    PREPARED.table(),
    LAID.table(),
    ALL_LAID.table(),
    DECLARES.table(),
    ALL_DECLARED.table(),
    INTERFACES_TO.table(),
    SETTLED.table(),
    UNSETTLED.table(),
    TOGETHER.left.table(),
    TOGETHER.waited.table(),
    RAN.table(),
    RAN_FROM.table(),
    BROUGHT.table(),
];
