//! Every table the program keeps, named in its interface with the row it holds.

use crate::commands::APPROVED_AT;
use crate::folders::LEFT;
use crate::logs::{ASKS, KEPT, NEXT_READING, READERS, READINGS, TO_SEE};
use crate::may::ALL_SAID;
use crate::older::{CHAIN_PLACES, FOR_OWNERS, LENT, NODES_SEEDED, OWNERS_SLOTS, SET_ASIDE};
use crate::open_slots::ALL_NOTED;
use crate::place::{LISTED, OPEN};
use crate::placements::{
    ACCEPTS_MIGRATED, ASKING, BESIDE, CLAIMED, CODES, FOLLOWING, INVITED, LACKS, NEXT_PLACEMENT,
    NO_ACCOUNT, NODE_OF, OPTIONAL, OWNED, PLACED, PLACED_AS, PLACERS_OF, RUNS, SLOTS,
};
use crate::rules::{LANES, NEXT};
use crate::share::MOST_LENT;
use crate::tables::{
    ACCEPTS, APPROVED, APPROVED_PLACES, COORDINATORS, COUNTS_BY_NAME, GIVEN, GIVEN_BY_NAME, GRANTS,
    HEARS, MAY, NODES, OPEN_SLOTS, OPENS_BY_LINK, OWNER_GRANTS, PLACED_FOR, SHARES, STARTS_AGAIN,
    TERMS, UNRUNNABLE,
};
use crate::waiting::{NEXT_WAITING, WAITING, WAITS_AT};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    NODES.table(),
    PLACED_FOR.table(),
    TERMS.table(),
    OPEN_SLOTS.table(),
    ALL_NOTED.table(),
    HEARS.table(),
    COORDINATORS.table(),
    OPENS_BY_LINK.table(),
    SLOTS.table(),
    LEFT.table(),
    PLACED.table(),
    NODE_OF.table(),
    OWNED.table(),
    ASKING.table(),
    PLACED_AS.table(),
    CODES.table(),
    OPTIONAL.table(),
    GRANTS.table(),
    crate::surplus::SEEN.table(),
    crate::surplus::ASKED.table(),
    crate::surplus::UNNAMED.table(),
    ACCEPTS.table(),
    ACCEPTS_MIGRATED.table(),
    LACKS.table(),
    SHARES.table(),
    MOST_LENT.table(),
    UNRUNNABLE.table(),
    RUNS.table(),
    STARTS_AGAIN.table(),
    PLACERS_OF.table(),
    FOLLOWING.table(),
    OWNER_GRANTS.table(),
    GIVEN.table(),
    GIVEN_BY_NAME.table(),
    MAY.table(),
    APPROVED.table(),
    APPROVED_PLACES.table(),
    APPROVED_AT.table(),
    ALL_SAID.table(),
    COUNTS_BY_NAME.table(),
    OPEN.table(),
    LISTED.table(),
    KEPT.table(),
    ASKS.table(),
    READERS.table(),
    READINGS.table(),
    TO_SEE.table(),
    NEXT_READING.table(),
    NEXT_PLACEMENT.table(),
    LANES.table(),
    NEXT.table(),
    CLAIMED.table(),
    NO_ACCOUNT.table(),
    INVITED.table(),
    FOR_OWNERS.table(),
    OWNERS_SLOTS.table(),
    LENT.table(),
    BESIDE.table(),
    SET_ASIDE.table(),
    CHAIN_PLACES.table(),
    NODES_SEEDED.table(),
    WAITING.table(),
    WAITS_AT.table(),
    NEXT_WAITING.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
