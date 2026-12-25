//! Every table the program keeps, named in its interface with the row it holds.

use crate::rules::{
    CONVERTED, EDITS, FOLLOWS, MOVED, NAMES, NEXT, NEXT_GROUP, OFFERS, OWNERS, SWITCHED,
    SWITCHES_NOTED, WATCHERS,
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
    NAMES.table(),
    SWITCHED.table(),
    SWITCHES_NOTED.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
