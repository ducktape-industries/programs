//! The tables, beside the live grant rows (`live/<call>/<account>`) and the
//! rows of nodes (`live-nodes/<call>/<account>`) the rules write through
//! `::program::live`.
use awaits_role::Several;
use resource_trait::Address;
use store::{Map, Set};

use crate::{Ask, Call, Knock};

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

/// Who answered each knock in [`KNOCKS`] that was answered.
pub const ANSWERED: Map<(String, u64), u64> = Map::new("answered/");

pub const PUBLIC: Map<String, Option<String>> = Map::new("public/");

/// Where each call started at a thing is held, by its id; kept after it ends, as the call is.
pub const HELD: Map<String, Address> = Map::new("held/");

/// The newest call started at each address, by [`spot`]: live until it is over, then the next one started
/// there takes the row; its end takes it. Every part of a thing is under the thing's own key.
pub const ON: Map<(String, String), String> = Map::new("on/");

pub const ASKS: Map<(String, u64), Ask> = Map::new("ask/");

pub const ANSWERS: Several = Several::new("asked-by/", "asked/");

pub const OUT: Set<(String, u64)> = Set::new("out/");

pub const DEVICES: Map<(String, u64), Vec<Vec<u8>>> = Map::new("devices/");

/// Each device's key, with the window it joined from last.
type JoinedFrom = Vec<(Vec<u8>, String)>;

pub const WINDOWS: Map<(String, u64), JoinedFrom> = Map::new("windows/");

pub fn spot(at: &Address) -> (String, String) {
    (at.resource.key(), at.anchor_key())
}

const OWN: &[::program::schema::Table] = &[
    CALLS.table(),
    MINE.table(),
    KNOCKS.table(),
    PUBLIC.table(),
    HELD.table(),
    ON.table(),
    ASKS.table(),
    ANSWERS.left.table(),
    ANSWERS.waited.table(),
    OUT.table(),
    DEVICES.table(),
    WINDOWS.table(),
    ANSWERED.table(),
    crate::upgrade::HERE.table(),
    crate::upgrade::PLACES.table(),
];

pub(crate) const TABLES: &[::program::schema::Table] =
    &::program::schema::joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);
