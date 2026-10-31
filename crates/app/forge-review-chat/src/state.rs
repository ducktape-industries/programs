//! Every table forge-review-chat keeps: the network's rules, owned by their first writer, the room
//! each open change is mirrored into, its source branch, the commits a status on which is told
//! there, every change each room was mirrored, whose statuses are told, and the notice count.
use ::program::Principal;
use store::{Item, Kind, Map, Owned, Set};

use crate::Rule;

pub struct RulesKind;

impl Kind for RulesKind {
    const KIND: &'static str = "forge-review-chat.rules";
}

pub const RULES: Item<Owned<Vec<Rule>, RulesKind>> = Item::new("rules");
pub const REPORTERS: Item<Owned<Vec<Principal>, RulesKind>> = Item::new("reporters");
pub const ROOMS: Map<(String, u64), String> = Map::new("room/");
pub const SOURCES: Map<(String, Vec<u8>), u64> = Map::new("source/");
pub const COMMITS: Map<(String, String), (u64, String)> = Map::new("commit/");
pub const POSTED: Item<u64> = Item::new("posted");
pub const ROOM_CHANGES: Set<(String, String, u64)> = Set::new("room-change/");
pub const INDEXED: Item<Vec<u8>> = Item::new("room-change-indexed");
pub const INDEX_DONE: Item<bool> = Item::new("room-change-done");
