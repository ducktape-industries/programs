//! Every table forge-chat keeps: each change's own room both ways, the rules and the room each open
//! change is mirrored into, its source branch, the commits told there, every change each room was
//! mirrored, whose statuses are told, the notice count and the posts whose answer it waits on.
use ::program::{Error, ExecCtx, Principal, code};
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
pub const OWN_ROOMS: Map<(String, u64), String> = Map::new("own/");
pub const CHANGE_OF_ROOM: Map<String, (String, u64)> = Map::new("own-of/");
pub const ARCHIVING: Map<u64, (String, u64)> = Map::new("archiving/");

pub(crate) fn next_notice(ctx: &ExecCtx) -> Result<String, Error> {
    let posted = POSTED
        .get(ctx)?
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "the posted count is exhausted"))?;
    POSTED.put(ctx, &posted);
    Ok(chat::namespace::id(
        &ctx.env().program,
        &format!("{posted:016x}"),
    ))
}
