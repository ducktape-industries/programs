//! Every table the program keeps, named in its interface with the row it holds.

use crate::state::{
    ADDED, ALERTS, ASKS, CHANGES, ENDS, FOLLOWS, LIVE_NOTICES, LOUD, NOTICE_WALK, NOTICES,
    NOTICES_SINCE, NOTIFIERS, OBJECTS, OF, PANELS, QUIETED, RANG, READ_AT, READ_LAST, READS,
    RECEIVED, RECEIVED_ON, REGISTERED, SEQ, TIMES, UNTAKEN, WORDS,
};
use ::program::schema::Table;

pub(crate) const TABLES: &[Table] = &[
    SEQ.table(),
    CHANGES.table(),
    TIMES.table(),
    NOTICES.table(),
    ENDS.table(),
    LIVE_NOTICES.table(),
    RECEIVED.table(),
    RECEIVED_ON.table(),
    OBJECTS.table(),
    ADDED.table(),
    OF.table(),
    REGISTERED.table(),
    UNTAKEN.table(),
    WORDS.table(),
    PANELS.table(),
    ASKS.table(),
    NOTIFIERS.table(),
    FOLLOWS.table(),
    ALERTS.table(),
    QUIETED.table(),
    LOUD.table(),
    RANG.table(),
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
