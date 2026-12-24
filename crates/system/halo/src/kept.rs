//! Every table the program keeps, named in its interface with the row it holds.

use crate::coordinators::COORDINATORS;
use crate::placements::{
    ACCEPTS, ACCEPTS_MIGRATED, CHAIN_PLACES, CLAIMED, CODES, FOLLOWING, GRANTS, LACKS,
    NEXT_PLACEMENT, NO_ACCOUNT, NODE_OF, NODES_SEEDED, OPTIONAL, OWNED, OWNER_GRANTS, PLACED,
    PLACED_AS, PLACERS_OF, RUNS, SLOTS, UNRUNNABLE,
};
use crate::rules::{LANES, NEXT};
use ::program::schema::Table;
use halo_contract::tables::{HEARS, NODES, PLACED_FOR, TERMS};

pub(crate) const TABLES: &[Table] = &[
    NODES.table(),
    PLACED_FOR.table(),
    TERMS.table(),
    HEARS.table(),
    COORDINATORS.table(),
    SLOTS.table(),
    PLACED.table(),
    NODE_OF.table(),
    OWNED.table(),
    PLACED_AS.table(),
    CODES.table(),
    OPTIONAL.table(),
    GRANTS.table(),
    ACCEPTS.table(),
    ACCEPTS_MIGRATED.table(),
    LACKS.table(),
    UNRUNNABLE.table(),
    RUNS.table(),
    PLACERS_OF.table(),
    FOLLOWING.table(),
    OWNER_GRANTS.table(),
    CHAIN_PLACES.table(),
    NODES_SEEDED.table(),
    NEXT_PLACEMENT.table(),
    LANES.table(),
    NEXT.table(),
    CLAIMED.table(),
    NO_ACCOUNT.table(),
    moves::TABLES[0],
    moves::TABLES[1],
];
