//! The tables, beside the live grant rows (`live/<call>/<account>`) the
//! rules write through `::program::live`.
use store::{Map, Set};

use crate::{Ask, Call, Knock, Place};

/// Each call, by its id.
pub const CALLS: Map<String, Call> = Map::new("call/");

/// Each person's calls: `(account, started, id)`, so a scan of an
/// account's prefix backwards reads its newest call first. A person is
/// here from being asked in (or joining) until they decline or leave, or
/// the call ends.
pub const MINE: Set<(u64, u64, String)> = Set::new("mine/");

/// Each knock at a call's door, by `(call, account)`: one per knocker,
/// knocked again in place; kept with its answer until the knocker knocks
/// again, withdraws or joins, so their view reads what was answered. The
/// call's end takes them all.
pub const KNOCKS: Map<(String, u64), Knock> = Map::new("knock/");

/// Until when each call waits for knocks, in the chain's seconds: written at
/// its start, at each knock, at each Join and at a Leave that leaves someone
/// in it, [`WAIT_SECONDS`](crate::WAIT_SECONDS) on. A call started before
/// there were knocks has no row until one of those, and is over as it was.
pub const WAITS: Map<String, u64> = Map::new("wait/");

pub const PUBLIC: Map<String, Option<String>> = Map::new("public/");

/// Where each call started at a place is held, by its id; kept after it
/// ends, as the call is.
pub const PLACES: Map<String, Place> = Map::new("place/");

/// The newest call started at each place, by [`spot`]: live until it is
/// over, then the next StartIn there takes the row; its end takes it.
pub const HERE: Map<(String, Option<u64>), String> = Map::new("here/");

pub const SEEN: Map<(String, u64), u64> = Map::new("seen/");

pub const ASKS: Map<(String, u64), Ask> = Map::new("ask/");

pub fn spot(place: &Place) -> (String, Option<u64>) {
    (place.channel.clone(), place.thread)
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CALLS.table(),
    MINE.table(),
    KNOCKS.table(),
    WAITS.table(),
    PUBLIC.table(),
    PLACES.table(),
    HERE.table(),
    SEEN.table(),
    ASKS.table(),
];
