//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    ADDED, FOLLOWS, LIVE, LIVE_NOTICES, LIVE_WALK, NOTICE_WALK, NOTICES_SINCE, OBJECTS, OF, PANELS,
    READ_AT, READ_LAST, READS, REGISTERED, TO, WORDS,
};
use ::program::schema::Table;
use notifications_contract::tables::{CHANGES, ENDS, NOTICES, RECEIVED, RECEIVED_ON, SEQ};

pub(crate) const TABLES: &[Table] = &[
    SEQ.table(),
    CHANGES.table(),
    NOTICES.table(),
    ENDS.table(),
    LIVE_NOTICES.table(),
    RECEIVED.table(),
    RECEIVED_ON.table(),
    OBJECTS.table(),
    ADDED.table(),
    TO.table(),
    OF.table(),
    LIVE.table(),
    LIVE_WALK.table(),
    REGISTERED.table(),
    WORDS.table(),
    PANELS.table(),
    FOLLOWS.table(),
    NOTICES_SINCE.table(),
    NOTICE_WALK.table(),
    READS.table(),
    READ_AT.table(),
    READ_LAST.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
