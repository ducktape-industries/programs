//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{
    CONVERTED, DEFAULT_NAMING, EDITS, FOLLOWS, MOVED, NEXT, NEXT_GROUP, OFFERS, OWNERS,
    POLICY_NAMING, WATCHERS,
};
use ::program::schema::Table;
use ownership_contract::{
    DEFAULTS, GROUP_STAMPS, GROUPS, LINKED, MEMBERS, ONLY_ME_POLICIES, OPEN, OWNED, POLICIES,
    POLICY_STAMPS, RECORDS,
};

pub(crate) const TABLES: &[Table] = &[
    POLICIES.table(),
    OWNED.table(),
    OPEN.table(),
    RECORDS.table(),
    LINKED.table(),
    DEFAULTS.table(),
    ONLY_ME_POLICIES.table(),
    GROUPS.table(),
    MEMBERS.table(),
    POLICY_STAMPS.table(),
    GROUP_STAMPS.table(),
    NEXT.table(),
    CONVERTED.table(),
    FOLLOWS.table(),
    MOVED.table(),
    OFFERS.table(),
    WATCHERS.table(),
    NEXT_GROUP.table(),
    OWNERS.table(),
    EDITS.table(),
    POLICY_NAMING.rows_table(),
    POLICY_NAMING.walk_table(),
    DEFAULT_NAMING.rows_table(),
    DEFAULT_NAMING.walk_table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
