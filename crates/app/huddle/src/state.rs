//! The tables, beside the live grant rows (`live/<call>/<account>`) the
//! rules write through `::program::live`.
use crate::Place;
pub use huddle_contract::state::*;

pub fn spot(place: &Place) -> (String, Option<u64>) {
    (place.channel.clone(), place.thread)
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CALLS.table(),
    MINE.table(),
    KNOCKS.table(),
    PUBLIC.table(),
    PLACES.table(),
    HERE.table(),
    ASKS.table(),
];
